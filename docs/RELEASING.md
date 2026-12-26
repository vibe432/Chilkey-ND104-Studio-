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

   The **Build** workflow then builds Linux, Windows and macOS and creates the Release with those files.
5. On the [Releases](../../../releases) page, edit the new release: paste the release notes and attach the two signed
   `.nd104update` files. They are made on your own computer with your private key (see `tools/make-windows-zip.sh` for
   Windows), so GitHub can't build them.

**Never commit the update signing key** (`~/.config/nd104/update_signing_key`).
