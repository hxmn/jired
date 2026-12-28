# BACKLOG-0012: A `NEW-` issue named by another file

Push creates every `NEW-` issue
before touching existing ones, but nothing orders one `NEW-` issue
against another, and neither `push` nor `State::rekey_issue` rewrites a
`NEW-` key that another file holds as its `parent:` or `epic:`. No test
covers an epic and its child created in one push. *From M2.8 and M3.5's
"Done when".*
