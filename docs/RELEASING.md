# Publishing a new version

Programs are never committed to the repository. They are attached to a [Release](../../../releases), and GitHub builds
most of them for you.

1. Set the new version in `rust/Cargo.toml` (`[workspace.package] version`), run `cargo build` in `rust/` so
   `Cargo.lock` follows, and update the version in `CLAUDE.md`.
2. Write the release notes in `docs/releases/v<version>.md`.
3. Commit, push, and wait for the **Build** check to pass.
4. Tag that commit and push the tag:

   ```sh
   git tag v1.0.15
   git push origin v1.0.15
   ```

   The **Build** workflow then builds Linux, Windows and macOS and creates the Release with those files and the
   release notes.
5. On the [Releases](../../../releases) page, edit the new release: attach the two signed
   `.nd104update` files. They are made on your own computer with your private key (see `tools/make-windows-zip.sh` for
   Windows), so GitHub can't build them.

   If the upload on the release page fails, commit the `manifest.json` and `manifest.sig` from the signed file (it is a
   zip) to `docs/releases/signed/v<version>-windows` or `-linux`. Once they are on `main`, GitHub makes the same update
   file from the release's programs and adds it. They hold no secret.

   For Linux, sign the two programs from the release's `Linux-x86_64.tar.gz`, not ones built on your own computer: a program
   built on a newer Linux doesn't start on older ones (the 1.0.14 update file needs GLIBC_2.44, so it can't run on
   Ubuntu 24.04). Studio refuses to install an update that can't start.

   Do this soon after the release appears: Studio looks for the newest release by itself and downloads the update file for
   its system. Until the file is there, Studio only offers the release page. The end of the file name is what it looks for:
   `-windows.nd104update`, `-linux.nd104update`, `-macos-aarch64.nd104update` or `-macos-x86_64.nd104update`.
   Pre-releases and drafts are not offered to anyone.

**Never commit the update signing key** (`~/.config/nd104/update_signing_key`).
