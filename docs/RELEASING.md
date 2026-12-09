# Releasing

```sh
tools/release.sh 0.2.2
```

The script builds a universal binary, signs it, publishes a GitHub release and updates the `i/tap` Homebrew formula.

## Signing

Every release is signed with one self-signed certificate, "Scattershot Code Signing". macOS ties Screen Recording permission to the signer, so a stable certificate keeps that permission across `brew upgrade`. An ad-hoc signature changes with every build, and users would have to grant permission again after each upgrade.

The identity lives outside the repo:

| File | What |
| --- | --- |
| `~/.config/scattershot/signing/identity.p12` | Certificate and private key |
| `~/.config/scattershot/signing/p12.password` | Password of `identity.p12` |
| `~/.config/scattershot/signing/cert.pem` | Certificate only |
| `~/.config/scattershot/signing/keychain.password` | Password of the signing keychain |
| `~/Library/Keychains/scattershot-signing.keychain-db` | Keychain `codesign` reads the identity from |

Back up `identity.p12` and `p12.password`. If they are lost, a new certificate means every user grants Screen Recording permission once more.

To set the identity up on another Mac, copy the signing folder to the same place, then:

```sh
dir=~/.config/scattershot/signing
kc=~/Library/Keychains/scattershot-signing.keychain-db
security create-keychain -p "$(cat $dir/keychain.password)" "$kc"
security set-keychain-settings "$kc"
security unlock-keychain -p "$(cat $dir/keychain.password)" "$kc"
security import $dir/identity.p12 -k "$kc" -P "$(cat $dir/p12.password)" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$(cat $dir/keychain.password)" "$kc"
security add-trusted-cert -r trustRoot -p codeSign -k "$kc" $dir/cert.pem
security list-keychains -d user -s ~/Library/Keychains/login.keychain-db "$kc"
security find-identity -v -p codesigning   # lists "Scattershot Code Signing"
```

`--HEAD` installs build from source and stay ad-hoc signed, so they need permission again after each upgrade.
