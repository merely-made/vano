# Notes on test262 expectations

`expectations.json` is a plain path-to-result map and cannot carry comments, so
known deviations are recorded here.

## What still fails

414 of the 49,461 files that run fail (test262 e4a5a93b, 2026-12-24):

- 393 belong to features that aren't there: `import defer` (94), the keyed
  promise functions (87), immutable array buffers (70), `ShadowRealm` (64), tail
  calls (34), decorators (24), JSON modules (11), text modules (6), and private
  fields refused by non-extensible objects (3). Decorators and `accessor` fields
  are a SyntaxError until they can be evaluated.
- Eleven come from `regress`, the crate that matches patterns: names of groups
  that occur twice (5), matching without regard to case (5, `/[^\W]/iu` matches
  neither "S" nor U+017F, `/s/i` matches U+017F), and a back reference that ends
  in the middle of a surrogate pair (1).
- Six evaluate source text with half of a surrogate pair in a pattern. The parser
  takes well-formed text only.
- `arguments-property-access-in-function.js` and `function-properties.js` in
  `staging/sm/extensions`: `f.arguments` of a sloppy function throws, `f.caller`
  answers.
- `keyed-destructuring-property-reference-target-evaluation-order-with-bindings.js`
  in `language/destructuring/binding`: inside of `with`, a target's name is looked
  up after the property is read, not before.
- `staging/sm/Date/non-iso.js`: some forms of dates outside of the standard.

## Annex B and intl402

`skip.json` skips `annexB` and `intl402`, so `metrics.json` counts neither as
run. `metrics-skipped.json` records a one-off run of each with the `annex-b`
features on (test262 e4a5a93b, 2026-12-24): annexB 1,076 of 1,086 pass, intl402
1,987 of 3,421. There is no Intl: what passes in intl402 are the calendars and
time zones of `Temporal`. It is not CI-gated and the CI gate is unchanged. What is
left of annexB: calls as assignment targets, which the parser refuses (7 files),
two patterns with half of a surrogate pair, and
`language/function-code/block-decl-func-skip-arguments.js`, which follows an older
text of the standard.
