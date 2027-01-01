# Workflows

- `ci.yml`: on every pull request, and before every release, runs the formatter, clippy (warnings
  are errors) and all tests on Windows and Linux.
- `installer.yml`: on every push to `main` that changes more than texts, builds the Windows setup,
  the portable `.zip`, the `.deb`, `.rpm` and `.tar.gz`, tries them, and publishes them as release
  `build-<n>`. Pull requests that touch the packaging only build and try them.
- `try-installs.yml`: by hand, or when the trial or the installing changes on a work branch, installs, updates, takes
  back and removes every published app on a real Windows computer (`examples/try_installs.rs`).
  It publishes nothing.

Actions of others are used by commit id, with the version as a comment, so that nobody can change
what runs here. To take a newer version, replace the id; a run's log shows the ids it used.
