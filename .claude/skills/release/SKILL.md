---
name: release
description: Ship a Deep Field release - complete the changelog and credit, set VERSION, tag, and check that the Release workflow and the website deploy finished. Use when asked to release, ship, tag or cut a version.
disable-model-invocation: true
---

# Release Deep Field

Releasing publishes a signed build to every installed copy through Sparkle, so do it only when
the owner asks. The full background is "Releasing" in `docs/DEVELOPMENT.md`.

1. Compare the commits since the last tag (`git log vX.Y.Z..`) with `## [Unreleased]` in
   `CHANGELOG.md`. Add any change or contributor that is missing, with the credit format in
   `CLAUDE.md`. The release notes are copied from the changelog.
2. Set `VERSION` and rename `Unreleased` to `## [x.y.z] - <date>`. CI checks that a section
   exists for `VERSION` (`just check-notes`).
3. Commit and push `main` (the owner can push to `main` directly; branch protection lets admins
   through).
4. Push an annotated tag: `git tag -a vx.y.z -m "Deep Field x.y.z" && git push origin vx.y.z`.
   A suffix (`vx.y.z-beta.1`) makes a prerelease that the update feed skips.
5. Watch the Release workflow (`gh run watch`). It builds, signs, notarizes and publishes on
   GitHub-hosted runners.
6. The workflow then pushes an empty `[deploy]` commit to narrowstacks/deep-field-website so the
   website rebuilds (it needs the `WEBSITE_DEPLOY_TOKEN` secret). If that step fails, push
   `chore: ship Deep Field x.y.z [deploy]` there by hand.

To try the whole pipeline without releasing, run the workflow by hand: `gh workflow run
release.yml --ref BRANCH` builds every artifact and publishes nothing.
