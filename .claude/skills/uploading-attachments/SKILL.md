---
name: uploading-attachments
description: Attach screenshots, GIFs or videos to a GitHub PR or issue with gh's --attach flag. Use when a PR or issue needs images, such as the screenshots CLAUDE.md requires for visual changes.
---

# Uploading Attachments

Attach the files at `$ARGUMENTS` to a GitHub PR or issue with the GitHub CLI's built-in
`--attach` flag. No browser, cookies or scripts are needed.

**Heads up:** Uploaded assets **cannot be deleted** from GitHub's CDN. Check with the user
before uploading sensitive screenshots.

## Workflow

1. If `$ARGUMENTS` is empty, ask for one or more file paths. Use PNG, JPEG, GIF, WebP or video files.
2. Run `gh auth status`. If it fails, tell the user to run `gh auth login`.
3. Check that this gh has the flag: `gh pr create --help | grep -- --attach`. If nothing prints,
   gh is too old; update it (for example `brew upgrade gh`) before going on.
4. Attach the files with one of these commands (up to 50 files each; repeat `--attach`):

   | Target | Command |
   |--------|---------|
   | New PR | `gh pr create --body-file body.md --attach ...` |
   | PR comment | `gh pr comment <n> --body-file body.md --attach ...` |
   | Existing PR body | `gh pr edit <n> --attach ...` (appends to the body) |
   | New issue | `gh issue create --body-file body.md --attach ...` |
   | Issue comment | `gh issue comment <n> --body-file body.md --attach ...` |

5. Put alt text after `#`: `--attach './login.png#The login error state'`.
6. To place an image in the text (for example a before/after table), reference it in the
   body as `![alt](./before.png)` and pass the same file with `--attach`. gh rewrites the
   reference to the uploaded URL. Paths in a `--body-file` are relative to its directory,
   then the working directory. Attached files the body does not reference are appended
   (for `gh pr edit`, appended to the existing body).
7. Confirm the upload. Read the posted body back and look for the asset URLs:

   ```bash
   gh pr view <n> --json body --jq .body | grep -o 'https://github.com/user-attachments/assets/[^) ]*'
   ```

   Use `gh issue view` for issues, or `gh pr view <n> --json comments --jq '.comments[-1].body'` for a comment.
   If no URL shows, the upload failed.
