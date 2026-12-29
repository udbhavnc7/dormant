# Publishing dormanq

The application is DORMANT. The npm package is `dormanq`, with both `dormanq` and `dormant` command aliases. The npm name `dormant` belongs to an unrelated project.

The first npm registry publication needs an npm account with permission to create `dormanq`. Do not put login credentials, access tokens or one-time codes into Git commits, issues or workflow logs.

1. Run the **npm package** GitHub workflow with publication unchecked. It builds the tarball from checksum-pinned official native archives, tests global and local installation on Windows/Linux with install scripts disabled, and attaches the tested tarball and checksum to the beta release.
2. Download `dormanq-0.2.0-beta.3.tgz` and its `.sha256` file from the release. Verify the checksum before publishing.
3. On your own machine, open a terminal in the download directory:

```sh
npm login
npm publish ./dormanq-0.2.0-beta.3.tgz --access public --tag latest
```

Complete npm's normal authentication and any requested second factor. `latest` is explicit so the requested unversioned install command resolves to this clearly documented beta.

4. Confirm the registry package points to `udbhavnc7/dormant`, then test a clean installation:

```sh
npm view dormanq name version repository.url
npm install -g dormanq
dormanq --version
```

After the first publication, the owner can configure npm trusted publishing for GitHub user `udbhavnc7`, repository `dormant`, workflow `npm.yml`. This is a separate account authorization step. The workflow's explicit publish option supports trusted publishing or an already authorized `NPM_TOKEN` repository secret; never send that token in chat. Publishing runs only after package and installation checks pass. Published versions are immutable: change the package version before changing a registry tarball.

For a new native version, update `npm/release-manifest.json` with its official archive names and checked SHA256 values, update the package version, and rerun the full workflow. Do not point a package at an arbitrary latest release or silently fall back to an unverified binary.
