# azazel

code: github.com/uttkarzsh/azazel

an ai teammate that triages your github issues. label an issue `azazel` and it reads your code, searches past issues, and replies with the likely cause, the files involved, possible duplicates and a difficulty estimate. then it labels the issue.

it is read-only by design: it can comment and label, but it can never change your code.

## how it works

    issue labeled -> signed webhook -> fastapi -> background job
      -> agent loop <-> read-only tools: files, code search, commits, issues
      -> plain code posts the comment and the labels

a small tool-calling loop with no agent framework. the model decides what to read next until it has an answer. it never writes anything itself.

## security

anyone can write an issue, so issue text is untrusted. the limits are in code, not just in the prompt:

- no shell, no code execution, no pushes
- file access can't leave the cloned repo or read `.git`, even through symlinks
- labels outside a fixed list are dropped, whatever the model writes
- hard limits on steps, tokens and search time

## evals

nine realistic issues against a demo repo with five planted bugs. labels, files and duplicates are checked exactly, and no model grades the output.

the traces showed the model finding a duplicate, naming it, then leaving off the `duplicate` label. asking for every label that fits fixed that but broke labels elsewhere. asking for `duplicate` only when it names one fixed it without breaking anything.

works with any openai-compatible model that supports tool calling.
