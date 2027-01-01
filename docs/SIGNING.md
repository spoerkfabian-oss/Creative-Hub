# Plan: own signatures for releases

Not built. The owner decided on 2027-01-01 to have a plan first.

## Why
The hub checks every download against a SHA-256, but that number comes from GitHub, like the file. Whoever can
publish releases in one of the repositories can therefore send any program to every user. A signature made with a key
that GitHub does not have closes this gap. It does not replace a Windows certificate: the warning of Windows stays.

## How
- One key pair for the suite (Ed25519). The public key is compiled into the hub, together with a second one in reserve.
- The signed text names the app, the build number and the SHA-256 of every file, so that an old or foreign file cannot
  be passed off as a new one. It is published as a further release file.
- The hub checks the signature before it uses a file. During the change it only reports a missing signature; once every
  app signs, it refuses.

## The decision that is open: where the private key lies
| Place | Good | Bad |
|---|---|---|
| Secret of a GitHub environment that needs the owner's click for each release | builds stay automatic but for that click | whoever takes over the account can also click |
| The owner's computer, a small "Sign" program | safe even if the GitHub account is taken over | each release waits for the owner; the sessions cannot publish alone |

The second is the only one that protects against a taken-over account, which is the reason for the whole plan.

## Before it starts
- The owner chooses the place, and keeps a copy of both private keys offline. If both are lost, every user has to
  install the hub again by hand.
- All apps agree on the file name and the format, because it cannot be changed easily afterwards.

Until then the best protection is two-factor sign-in for the GitHub account.
