# A Backend hears when its Terminal's command ends

A Backend can open a Terminal that runs a command line (ADR 0015), and it never hears of it again. The issues Plugin (ADR 0022) opens one for you to sign in with `gh auth login`, and should ask again once you have, without you clicking anything. yap knows when that command ends: Shell integration marks the shell showing its prompt again (ADR 0003). So it tells the Backend.

The `terminal` line may now be an object with an `id` the Backend chooses:

```
write:  {"to":"terminal","message":{"run":"gh auth login --hostname github.com","id":"login"}}
read:   {"from":"terminal","message":{"id":"login","ended":true}}
```

- **`ended`**: the Terminal's shell showed its prompt again after the command started. The command may have failed: the marks carry no exit code. The Backend checks for itself what it needs, such as `gh auth status`.
- **`closed`**: the Terminal closed before the command ended, `{"id":"login","closed":true}`.
- **Nothing** comes for a Terminal without Shell integration (a shell that isn't zsh, bash or fish, the integration turned off, or macOS's own `/bin/bash`, which is too old to leave its marks). A Backend must not depend on hearing, and its Card keeps a way to go on by hand, such as an Ask again button.
- It comes once per Terminal, to the Backend that opened it, only while that Backend's Card is open. A Card that comes back with the Layout doesn't hear of Terminals opened before.
- A plain string `terminal` line opens a Terminal as before, and hears nothing.

## Considered Options

- **The Backend polls** for what the command was meant to change, `gh auth status` every few seconds: no interface change, but it asks the network for as long as you leave the Card, and every Plugin writes its own loop.
- **The exit code too**: the Shell integration would have to report it (OSC 133 D), for every command, to answer one Backend's question it can ask more exactly itself.
- **The Backend runs the command itself**: it gets the exit code, but the command isn't in a Terminal you can type in, which sign-ins and installs need.

## Consequences

- yap keeps, per Terminal a Backend opened with an `id`, which Backend and `id` to tell, until its command ends or the Terminal closes.
- Every Plugin with a Backend can use it, the Docker Card's shell among them.
