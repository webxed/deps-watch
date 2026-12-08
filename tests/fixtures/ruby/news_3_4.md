# NEWS for Ruby 3.4.0

This document is a list of user-visible feature changes
since the **3.3.0** release, except for bug fixes.

## Language changes

* `it` is added to reference a block parameter.
* String literals now emit a deprecation warning when mutated.

## Core classes updates

* `Array#fetch` now accepts a block.

## Compatibility issues

* `String#+` no longer mutates a frozen string.
