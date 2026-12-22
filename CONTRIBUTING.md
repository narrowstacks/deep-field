# Contributing to Deep Field

Bug reports, ideas and pull requests are welcome.

## Build and check

The commands go through [just](https://github.com/casey/just) (`brew install just`); `just` lists
them.

```bash
just app                                # build build/DeepField.app
just check check-core check-customization
```

If you changed a scene or a shader, also render a snapshot of it (`just swift`, then
`just snapshot <scene>`), since shaders compile only when the app runs. For any visible change, including to the Customize window, add images to the pull
request (before and after for changes and fixes), and a short video if a still can't show it.
[`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) covers the rest.

## Changelog and credit

Add a line about what changed for users under `## [Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md),
in the same pull request, unless nothing changed for them. Contributors are credited there, and so in the release notes, by GitHub
username: end the line with `Thanks to @username ([#22](link to the pull request)).` Once the pull
request has a number, fill it in, or the maintainer will. People who report a bug or suggest a
feature in an issue are credited the same way.

## License agreement

Before your first pull request is merged, you'll be asked to sign the
[Contributor License Agreement](CLA.md) with a comment on it.
