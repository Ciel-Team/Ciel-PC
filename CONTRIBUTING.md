# Contributing

Thanks for considering a contribution to Ciel Desktop. Bug reports, focused fixes, documentation
improvements, tests and thoughtful feature proposals are all welcome.

## Before starting

- Search existing issues and pull requests to avoid duplicating work.
- For a substantial change, open an issue first to discuss the approach.
- For a small documentation or typo correction, a pull request is fine.
- Check [known limitations](CANT_DO.md) before proposing work that may already be blocked by an
  external service or platform restriction.

## Development setup

Install the latest stable Rust toolchain and the platform dependencies listed in the
[README](README.md#build-from-source). Clone the repository and run the desktop app:

```sh
git clone https://github.com/diimhaze/Ciel-PC.git
cd Ciel-PC
cargo run -p ciel-ui
```

## Checks

Before opening a pull request, run:

```sh
cargo xtask check
```

You can also run the individual checks:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

If a change is platform-specific, test it on the relevant operating system when possible and
say exactly which platform you tested. Do not describe an untested platform as verified.

## Code and documentation guidelines

- Keep changes focused and consistent with the existing Rust style and crate boundaries.
- Add or update tests when changing behaviour.
- Update user-facing documentation when commands, settings, features or limitations change.
- Avoid adding dependencies unless they provide clear value; explain new dependencies in the
  pull request.
- Do not commit build output, personal profiles, private logs, API keys, OAuth secrets or signing
  material.
- Do not add copied assets or code unless their origin and redistribution terms are clear.
  Preserve applicable copyright notices and third-party licence files.

## Pull requests

A useful pull request includes:

- A clear explanation of the problem and the proposed change.
- The related issue, if one exists.
- Tests and checks that were run, including any that could not be run.
- The operating systems and app versions tested.
- Screenshots or short recordings for visible UI changes, with personal information removed.

Keep each pull request focused. Be prepared to discuss the trade-offs and make follow-up changes
based on review.

## Licensing

The root project is distributed under the GNU GPL version 3. Contributions to the project are
expected to be compatible with that licence. Files or assets with separate terms must retain
their required notices. See [LICENSE](LICENSE) and
[third-party notices](THIRD_PARTY_NOTICES.md).
