# A Backend can open a Terminal

The Docker Card should open a shell in a running container, and that shell belongs in a Terminal: a Session you can type in, scroll and keep. A Plugin's Card can't run anything (ADR 0009), and its Backend can run programs, but not where you can type in them (ADR 0013).

So a Backend can write one more line:

```
{"to":"terminal","message":"docker exec -it shop-db-1 bash"}
```

yap opens a new Terminal in the window of the Backend's Card, and its shell runs that command line at its first prompt, as `yap terminal --run` does. A line from a Card that is closing, or with a blank command line, opens nothing. The Docker Card asks its Backend with `{"shell": ID}`, and the Backend writes the line only for an ID or a name as Docker makes them, so nothing else reaches the command line. It runs the richest shell the container has, of zsh, bash, ash and sh, and the Card offers a shell only in a container that has one.

## Considered Options

- **The Frontend opens it, with a `yap.openTerminal(command)`**: the Frontend is the sandboxed part, which may come from a Plugin with no Backend. Letting it run command lines would give every Plugin what installing a Backend asks you to allow.
- **The Backend runs `yap terminal --run` itself**: that opens the Terminal in the window of the Terminal it runs in, and a Backend runs in none.
- **A Terminal Card that runs a program instead of a shell**: a Terminal is a Session in your login shell, and that shell is what finds `docker` with your `PATH` and keeps the Session when the program ends.

## Consequences

- A Backend can now put a command line in front of you, in a Terminal, and run it there. It could already run any program with your rights, so this asks nothing more of you.
- The command line runs in your login shell, so a Backend must quote what it puts in it.
