# Security policy

## Supported development line

SLRusted is currently an experimental public beta. The active development branch is `beta`; historical alpha versions are not maintained as supported security releases. No service-level guarantee or unrestricted production security certification is offered during beta.

## Reporting a security issue

Please do not publish exploit instructions, crash payloads, credentials or sensitive logs in public issues, discussions or pull requests. Use GitHub's private vulnerability reporting feature on the repository's [Security tab](https://github.com/klo344343/SLRusted/security) if it is available. If it is not enabled, contact the repository maintainer privately using a trusted channel you already know, and request a secure reporting channel before sending sensitive details.

An initial report can include the affected version/commit, operating system, broad affected feature, observed impact and any safe defensive mitigation. Remove personal data and secrets. Maintain confidentiality until the maintainers have assessed the issue and arranged a disclosure. Do not test against public or third-party servers without their explicit authorization.

## Operator responsibilities

- Start with a local-only profile and only use Central Server/public listing where the operator is authorized. Maintain normal authentication, permissions, global bans and trust checks; do not bypass them for convenience.
- Use matching verified binaries and data; protect credentials and keys, avoid exposing admin interfaces unnecessarily, and install only trusted plugins. SLForge plugins run in the server process, not in a sandbox.
- Record the version and preserve private diagnostic evidence when investigating a problem. Keep data, credentials and logs out of the public repository.

Ordinary gameplay bugs that do not pose a security concern belong in the normal [issue tracker](https://github.com/klo344343/SLRusted/issues).
