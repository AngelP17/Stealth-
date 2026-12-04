#!/usr/bin/env python3
"""Experimental dual-signature proof; never a release trust mechanism."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def run(*args, check=True):
    return subprocess.run(["openssl", *map(str, args)], check=check,
                          capture_output=True, text=True, timeout=30)


def keypair(directory, name, algorithm):
    private = directory / (name + ".key")
    public = directory / (name + ".pub")
    run("genpkey", "-algorithm", algorithm, "-out", private)
    run("pkey", "-in", private, "-pubout", "-out", public)
    return private, public


def sign(private, message, signature):
    start = time.perf_counter_ns()
    run("pkeyutl", "-sign", "-rawin", "-inkey", private,
        "-in", message, "-out", signature)
    return time.perf_counter_ns() - start


def verify(public, message, signature):
    return run("pkeyutl", "-verify", "-rawin", "-pubin", "-inkey", public,
               "-in", message, "-sigfile", signature, check=False).returncode == 0


def manifest(path):
    with path.open("rb") as stream:
        digest = hashlib.sha256()
        size = 0
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
            size += len(chunk)
    return (json.dumps({"schema": "stealth-experimental-artifact-v1", "size": size,
                        "sha256": digest.hexdigest()}, sort_keys=True, separators=(",", ":")) + "\n").encode()


def proof(directory, artifact):
    message = directory / "manifest.json"
    message.write_bytes(manifest(artifact))
    checks, metrics = {}, {}
    keys, signatures = {}, {}
    for name, algorithm in (("classical", "ED25519"), ("pq", "ML-DSA-65")):
        private, public = keypair(directory, name, algorithm)
        signature = directory / (name + ".sig")
        elapsed = sign(private, message, signature)
        keys[name], signatures[name] = public, signature
        checks[name + "_valid"] = verify(public, message, signature)
        _, wrong_public = keypair(directory, name + "-wrong", algorithm)
        checks[name + "_wrong_key_rejected"] = not verify(wrong_public, message, signature)
        damaged = directory / (name + "-damaged.sig")
        data = bytearray(signature.read_bytes())
        data[0] ^= 1
        damaged.write_bytes(data)
        checks[name + "_tampered_signature_rejected"] = not verify(public, message, damaged)
        rotated_private, rotated_public = keypair(directory, name + "-rotated", algorithm)
        rotated_signature = directory / (name + "-rotated.sig")
        sign(rotated_private, message, rotated_signature)
        checks[name + "_rotation"] = (verify(rotated_public, message, rotated_signature)
                                      and not verify(rotated_public, message, signature)
                                      and not verify(public, message, rotated_signature))
        metrics[name] = {"algorithm": algorithm, "signature_bytes": signature.stat().st_size,
                         "public_pem_bytes": public.stat().st_size, "sign_subprocess_ns": elapsed}

    def strict(candidate, candidate_keys, candidate_signatures):
        return all(name in candidate_keys and name in candidate_signatures and
                   verify(candidate_keys[name], candidate, candidate_signatures[name])
                   for name in ("classical", "pq"))

    checks["dual_signature_required"] = strict(message, keys, signatures)
    for name in keys:
        checks[name + "_missing_rejected"] = not strict(
            message, keys, {k: v for k, v in signatures.items() if k != name})
    changed = directory / "changed.json"
    changed.write_bytes(message.read_bytes().replace(b'"sha256":"', b'"sha256":"0', 1))
    checks["tampered_manifest_rejected"] = not strict(changed, keys, signatures)
    def strict_artifact(candidate):
        return manifest(candidate) == message.read_bytes() and strict(message, keys, signatures)

    checks["artifact_matches_manifest"] = strict_artifact(artifact)
    altered = directory / "altered-artifact"
    altered.write_bytes(b"deliberately different synthetic artifact")
    if manifest(altered) == message.read_bytes():
        altered.write_bytes(b"another different synthetic artifact")
    checks["artifact_substitution_rejected"] = not strict_artifact(altered)
    return checks, metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifact", type=Path, help="optional real artifact, read only")
    args = parser.parse_args()
    result = {"schema": "stealth-pqc-proof-v1", "experimental": True, "passed": False}
    os.umask(0o077)
    try:
        result["openssl"] = run("version").stdout.strip()
        with tempfile.TemporaryDirectory(prefix="stealth-pqc-") as temporary:
            directory = Path(temporary)
            artifact = args.artifact
            if artifact is None:
                artifact = directory / "fixture.bin"
                artifact.write_bytes(b"Stealth experimental artifact\x00\x01\xff")
            result["checks"], result["metrics"] = proof(directory, artifact)
            result["passed"] = all(result["checks"].values())
    except (OSError, subprocess.SubprocessError, ValueError) as exc:
        result["error"] = type(exc).__name__
    print(json.dumps(result, sort_keys=True))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
