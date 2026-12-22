# Security policy

This policy covers every PlayDQMJ1 repository and service. In brief in [French](https://security.dqmj1.wiki/fr/) and in [Japanese](https://security.dqmj1.wiki/ja/).

## Report a vulnerability

Report it privately, never in a public issue, a pull request or a discussion: through a [GitHub private report](https://github.com/FantasmaGlad/playdqmj1-client/security/advisories/new), whichever repository is affected, or by an encrypted email to [security@dqmj1.wiki](mailto:security@dqmj1.wiki).

Fetch the key. The fingerprint that the second command shows must be the one below: compare them, and stop if it says that the key is revoked or expired. Then encrypt.

```sh
curl --fail --remote-name https://security.dqmj1.wiki/security.asc
gpg --show-keys --with-fingerprint security.asc
gpg --armor --encrypt --recipient-file security.asc report.txt
```

`EE53 031A 96AC F37A 4650  666E E5E2 E368 F2A1 F706`

The same key is published at [security.dqmj1.wiki](https://security.dqmj1.wiki) and named by the signed [security.txt](https://security.dqmj1.wiki/.well-known/security.txt) (RFC 9116).

## What to include

The version or commit, the system, the steps to reproduce and the effect. Never attach a ROM, a save file or any other game data: describe the bytes that matter, or a program that builds them.

## What happens next

The goals are an acknowledgment within 7 days, a first assessment within 30 days and disclosure with the fix within 90 days. They are goals, not commitments. You are told when the fix is released, and credited in the advisory unless you ask not to be. There is no bounty.

## Supported versions

Only the latest release of each repository receives fixes. Until the first release, only the main branch does.

## Scope

Covered: the latest release and the main branch of every PlayDQMJ1 repository, the game page and portal at play.dqmj1.wiki, the PvP server, the public API, dqmj1.wiki, security.dqmj1.wiki and the release workflows.

Not covered: denial of service tests, access to the data of other players, social engineering, scanner findings without a demonstrated effect, and flaws of the original game or console.

## Good faith

Good-faith research is welcome. Test the server on your own machine: it is the same program as the public one. Do not access, change or delete data that is not yours, and stop at the first proof of a flaw. Research that follows these rules will not be pursued.

## Check a release

Every release holds `SHA256SUMS` and its signature `SHA256SUMS.asc` by the release key:

`7AF3 AFFC F710 2D5D 244F  1D6F 73F4 573A 6E27 8260`

The commands are at [security.dqmj1.wiki](https://security.dqmj1.wiki). A release without a valid signature is not an official one.
