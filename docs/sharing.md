# Sharing your creations

Made something in the **Create** tab? Press **Share** on your mod to put it out there.

## GitHub (Community creations)

![The share dialog](sharing/publish.png)

1. **Sign in with GitHub.** You get a short code to enter on github.com. The app only asks for `public_repo`, which lets it make and update public repos. (If your build doesn't have code sign-in, paste a [token](https://github.com/settings/tokens/new?scopes=public_repo&description=Balatro%20Mod%20Menu) with the `public_repo` box ticked.) The sign-in is saved on your computer only, in `sharing.json` next to the app's settings.
2. **Pick a repo name** and, if you like, say what's new.
3. **Publish.** The app:
   - makes a public repo (or updates the one it made before),
   - uploads the mod in the usual Steamodded layout: the manifest, `main.lua`, `assets/1x` and `assets/2x`, plus `thumbnail.png` (the picture Browse shows) and `balatro-mod-menu.json` (your project, so people can remix it),
   - writes a README with every joker and card, its art and its text, and install steps (edit it on GitHub and delete the first line to keep your own; the app won't touch it after that),
   - tags the repo `made-with-balatro-mod-menu`, `balatro-mod` and `steamodded`,
   - makes a release `v<version>` with `<repo>.zip` attached.

![After publishing](sharing/published.png)

To ship an update, bump the version in **Mod settings** and press **Update**. People who installed it see the update like any other mod. Publishing the same version again remakes that release.

## Community creations in Browse

![Community creations](sharing/community.png)

**Browse › Community creations** lists mods made in the Create tab. New ones show up within a minute (the app asks GitHub for repos with the `made-with-balatro-mod-menu` topic), and the mod index picks them up on its next run (every 6 hours) with their versions and thumbnails. Creations get a **Creation** tag on their card.

On a creation's page, **Remix** copies it into your own Create tab, art included, as "Name (remix)" with its own prefix so it can sit next to the original.

## Thunderstore

![Thunderstore tab](sharing/thunderstore.png)

- **Download package zip** builds a package in Thunderstore's format (`manifest.json`, a 256×256 `icon.png` made from your first card, `README.md`, and the mod files) that you can upload on [thunderstore.io](https://thunderstore.io/c/balatro/create/).
- **Upload from here**: make a team on Thunderstore, add a service account to it and paste its token with the team name. The app uploads the package to the Balatro community with the same calls `tcli publish` uses.

Thunderstore needs a plain version like `1.0.0`, a package name of letters, numbers and `_`, and lists Steamodded as a dependency (on by default).

## For maintainers

- **Code sign-in** needs a GitHub OAuth app with *device flow* turned on (GitHub › Settings › Developer settings › OAuth Apps › New, any homepage and callback URL, then tick "Enable Device Flow"). Put its client id in the repo variable `BMM_GITHUB_CLIENT_ID` (Settings › Secrets and variables › Actions › Variables). Release builds bake it in; builds without it fall back to a pasted token.
- The index builder (`index.yml`) searches the creation topic first, so new creations get in even with no stars. Entries made from creations carry `made_with_app: true`.
