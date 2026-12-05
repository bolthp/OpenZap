# winget manifests

Manifests for the Windows Package Manager community repository
(microsoft/winget-pkgs), in its folder layout: copy
`manifests/b/bolthp/OpenZap/<version>` into a fork of winget-pkgs and open
one pull request per version.

For a new version: copy the folder, then change `PackageVersion`, the URLs,
`InstallerSha256` (SHA-256 of the release `.msi`), `ProductCode` (new for
every MSI build) and `ReleaseDate`. The `UpgradeCode` never changes.

Check before submitting (Windows):

    winget validate --manifest <version folder>
    winget settings --enable LocalManifestFiles   # once, as administrator
    winget install --manifest <version folder>
