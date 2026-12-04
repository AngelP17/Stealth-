# Experimental post-quantum artifact verification

Run with Python 3.9+ and OpenSSL 3.5+:

```sh
python3 scripts/pqc_release_proof.py
python3 scripts/pqc_release_proof.py --artifact path/to/stealth-release.zip
```

The proof generates ephemeral Ed25519 and ML-DSA-65 keys in a private temporary directory. Both signatures cover the same canonical JSON manifest (schema, byte length and SHA-256 digest). Strict verification requires both signatures and a matching artifact. It exercises positive verification, wrong-key rejection, damaged signatures, missing signatures, manifest tampering, artifact substitution and rotation of both key types. Failure exits nonzero and emits a machine-readable JSON verdict. Keys and signatures are discarded; no secrets or real release artifacts are published.

The signature and PEM sizes are measured from the actual outputs. Signing durations include subprocess startup and are smoke observations, not statistically valid algorithm benchmarks.

## Boundaries

This is an interoperability and policy experiment, not a production signing tool. It does not establish signer identity, trusted key distribution, revocation, rollback protection, provenance, certificate validation, standardized composite signatures, or FIPS-validated operation. It uses locally generated keys and does not modify the existing release workflow or the beta. Public release signing requires a separate threat model, protected signing keys, independently distributed trust anchors, version/identity binding, verification tooling and an explicit release decision.

References: [NIST FIPS 204](https://csrc.nist.gov/pubs/fips/204/final), [OpenSSL 3.5 pkeyutl](https://docs.openssl.org/3.5/man1/openssl-pkeyutl/).
