# SPEC-0011: ADF links, media and ids

What ADF, Jira Cloud's rich text format, requires, and what `convert::adf` sends.

## Attachments and images

- ADF has no link target for an attachment. `^name` is wiki markup's form, and a link into the
  attachment folder reads back as it. `push_inline` sends the text without a link, rather than a link
  that leads nowhere.
- An ADF media node needs an id from Cloud's media store. A file in the working copy has none.
  `push_inline` sends an image as a link to its target; before that it was dropped.

## Issue keys

- The server links a bare issue key by itself. `push_inline` sends the key as plain text.

## Task lists

- ADF requires a `localId` on a task list and on each item. Markdown has nowhere to keep it, so
  `convert::markdown::convert_list` leaves it out and `local_id` derives one from the list.
