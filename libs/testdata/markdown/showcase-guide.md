# Guide

Everything about running cells.

## Execution model

1. The client sends the cell source (markdown) to the server.
2. The server parses the markdown and extracts directives.
   - directive comments look like `<!-- dynrt:... -->`
   - payload blocks use fenced info strings
3. The kernel runs the resolved function.

### Directives

- `dynrt:kernel` picks the kernel by id
- `dynrt:fn` names a registered function and its args
- `dynrt:hooks` lists pre/post hooks

## Notes and alerts

> [!NOTE]
> Directives are invisible when the markdown is rendered.

> [!WARNING]
> Unknown directives are passed through untouched.

A footnote reference here[^1] and some math $E = mc^2$ inline.

## Appendix

Term

: Definition of the term

Another

: Second definition

[^1]:
    The footnote text.
