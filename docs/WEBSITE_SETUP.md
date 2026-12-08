# Website and privacy notice

Static project site: `docs/index.html`, `docs/style.css`, `docs/datenschutz.html`, `docs/impressum.html`.

## Enable hosting

In repository Settings → Pages, select **Deploy from a branch**, **main**, **/docs**, then Save. Expected homepage: https://femn0x.github.io/Payjar/ ; privacy URL: https://femn0x.github.io/Payjar/datenschutz.html . Check the live URLs before using them.

## Release checklist

- The legal pages are explicitly drafts. The responsible publisher must verify and complete controller/provider identity, appropriate business contact details, legal bases, recipients, retention, data transfers and relevant supervisory authority. Do not commit a minor's private contact details.
- Verify that the actual Android/Web/Desktop build loads Monaco and workers locally, that no third-party network requests occur during ordinary editing/execution, that Android backup exclusions are present in the merged release manifest, and that Google Play Data safety declarations match the shipped binary. The website itself is static with no external scripts/fonts or analytics. Existing installations and previously created backups are not retroactively cleared.
- The IDE links to a local bundled copy in `react-ide/public/datenschutz.html`. Update both HTML copies whenever the policy changes.
- Only use the live policy URL for Play Console after review and completion, and verify the link in the built app.
