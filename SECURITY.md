# Security Policy

The security of Ciel and its users matters. Please report suspected vulnerabilities privately
so they can be assessed before details are made public.

## Reporting a vulnerability

1. Check the repository's **Security** tab for the private vulnerability reporting option.
2. If private reporting is not enabled, contact the repository maintainer through the
   [maintainer's GitHub profile](https://github.com/diimhaze). Do not post an exploitable
   vulnerability in a public issue, discussion or pull request.
3. Include the affected version or commit, the platform, the steps needed to reproduce the
   problem, and a description of its possible impact.

Please do not include passwords, access tokens, API keys, OAuth secrets, private listening data
or other personal information in a report unless the maintainer has provided a safe way to
exchange it. Redact secrets from logs and screenshots.

## Scope

This policy covers the Ciel Desktop source code, its build and release process, and features
implemented in this repository. Vulnerabilities in an external music provider, operating
system, library or service should also be reported to the relevant project or provider.

Cross-device pairing and networking features should only be tested between devices and networks
you own or are authorised to assess. Review [known limitations](CANT_DO.md) before relying on
these features in an untrusted network environment.

## Supported versions

Please reproduce reports on the latest available release or the current `main` branch when
possible. Older releases may not receive security fixes.

There is no guaranteed response or remediation time. The maintainer will review reports and
may ask for additional details before deciding on a fix or disclosure date.

## Keeping your installation safe

- Download application builds only from the project's official
  [GitHub Releases](https://github.com/diimhaze/Ciel-PC/releases).
- Keep Ciel and your operating system up to date.
- Never share OAuth secrets, API keys, signing keys or private configuration files.
- Do not commit credentials to the repository. Use local environment variables or the
  appropriate GitHub Actions secret when a build requires them.
