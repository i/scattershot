# Releasing

```sh
tools/release.sh 0.2.4
```

The script builds `Scattershot.app` as a universal bundle (Info.plist from `packaging/macos/Info.plist`), signs it, publishes it as a zip on a GitHub release and updates the `i/tap` Homebrew cask.

## Signing

Every release is signed with one self-signed certificate, "Scattershot Code Signing". For an app bundle, macOS keys Screen Recording permission by bundle ID (`sh.scattershot`) and signer, so the same certificate keeps that permission across `brew upgrade`. A bare binary is keyed by its path instead, which changes with every Homebrew version; that is why it ships as an app.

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
