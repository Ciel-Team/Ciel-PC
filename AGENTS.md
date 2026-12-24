# AGENTS.md

## Ownership

Ciel for desktop belongs to [diimhaze](https://github.com/diimhaze), who maintains it.
`Ciel-Team/Ciel-PC` is a mirror.

## Upstream

<https://github.com/diimhaze/Ciel-PC>

If you fork this repository, please keep that link, and sync from it:

```sh
git remote add upstream https://github.com/diimhaze/Ciel-PC.git
git fetch upstream
```

## Contributions

- Open pull requests against `main` upstream.
- Run `cargo xtask check` before you push.
- Contributors so far: diimhaze and 0xsynix. The
  [commit history](https://github.com/diimhaze/Ciel-PC/commits/main) has the full record.

## Licence

[GPL-3.0](LICENSE). Borrowed code keeps its own licence: the song analysis in
`crates/ciel-audio/src/analysis` is AGPL-3.0, and other borrowed parts have their licence files
beside them. If you share a fork or a build of it, publish its source under the same terms and
keep these notices.
