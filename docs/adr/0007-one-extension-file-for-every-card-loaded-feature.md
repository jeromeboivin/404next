# One extension file for every card-loaded feature: /404NEXT/404NEXT.BIN

Superseded by [ADR 0009](0009-plugins-on-the-card.md): one file each, loaded by a host.

[ADR 0004](0004-load-the-sample-browser-from-the-card.md) put the sample browser's code in a card file,
`/404NEXT/BROWSER.BIN`, and said later extensions could be loaded the same way. Pattern render is the first. The
loader in the update file knows one path, one base address and one state, and the free area it lives in is full
to the byte, so a second file would need room the update file doesn't have. We decided that every card-loaded
feature goes in the one file, renamed `/404NEXT/404NEXT.BIN` from 3.01, sharing the 16 KB of reserved RAM
(the browser uses 7.4 KB of it in 3.00).

## Considered Options

- **A second file for pattern render:** each feature updated on its own. Rejected: no room in the loader.
- **Keep the name `BROWSER.BIN`:** no change for owners. Rejected: the name would no longer say what the file is.

## Consequences

- Owners upgrading to 3.01 copy `404NEXT.BIN` and may delete `BROWSER.BIN`; the install guide and the release
  assets change once. A 3.00 `BROWSER.BIN` is not read by the 3.01 loader.
- The file's header gains entry points for each feature, and its magic's interface version changes.
- When the 16 KB run out, the reserved RAM grows from Roland's heap, or features load in turn into it.
