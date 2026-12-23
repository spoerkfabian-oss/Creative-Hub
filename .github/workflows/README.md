# Workflows

- `ci.yml`: on every pull request, and before every release, runs the formatter, clippy (warnings
  are errors) and all tests on Windows and Linux.
- `installer.yml`: on every push to `main` that changes more than texts, builds the Windows setup,
  the portable `.zip`, the `.deb`, `.rpm` and `.tar.gz`, tries them, and publishes them as release
  `build-<n>`. Pull requests that touch the packaging only build and try them.
