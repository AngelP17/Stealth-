# Security

Report suspected vulnerabilities privately to the repository owner using GitHub private vulnerability reporting if enabled, or a private contact channel. Do not post exploit details or private images in public issues. Include a minimal synthetic reproducer, affected commit/version, expected and observed behavior, and resource impact.

Stealth parses untrusted image data. Input limits and fuzzing reduce risk but do not provide a process sandbox or a hard memory cap. The browser version does not upload images in its current implementation; the hosting origin and build provenance remain part of the trust boundary. Native binaries are unsigned. Verify release checksums and run untrusted input in an appropriately isolated environment.

Security support is best effort; no response-time SLA or production assurance is promised.
