# Notes on test262 expectations

`expectations.json` is a plain path-to-result map and cannot carry comments, so
known deviations are recorded here.

- `staging/sm/RegExp/unicode-ignoreCase-escape.js` (FAIL): `/[^\W]/iu` does not
  match "S", "s" or U+017F. Introduced by f16a746b (RegExp matching moved from
  the `regex` crate to `regress` 0.11.1); a bug in `regress`, not in this
  repository.
- `language/{expressions,statements}/class/decorator/`, `language/statements/using/`,
  `language/statements/await-using/` and the `using` heads of `for-of` (FAIL):
  decorators, `using` and `await using` are refused with a SyntaxError until they
  can be evaluated. 26 of these files passed while decorators were ignored and
  `using` was compiled as `const`.

## Annex B and intl402

`skip.json` skips `annexB` and `intl402`, so `metrics.json` counts neither as
run. `metrics-skipped.json` records a one-off run of each with the `annex-b`
features on (test262 e4a5a93b, 2026-12-23): annexB 993 of 1,086 pass, intl402
31 of 3,421 (there is no Intl). It is not CI-gated and the CI gate is unchanged.
What is left of annexB: `RegExp.prototype.compile`, the static properties of
`RegExp` that remember the last match, HTML-like comments, calls as assignment
targets, and `document.all`.
