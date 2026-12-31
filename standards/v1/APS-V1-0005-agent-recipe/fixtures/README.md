# Conformance Vectors for Consumers

This crate checks contracts and values. It makes no HTTP request, reads no answer
and collects no files, so its own tests cannot show that a consumer does. These
JSON files hold cases that a consumer can run against its own code. Each has a
`schema` and a list of `cases`, and each case has a unique `name`.

## `http-requests.json` (spec section 5.4)

| Field | Meaning |
|-------|---------|
| `base_url` | What `credential.ref` resolves to. |
| `operation` | One entry of `operations`, as in a `tool.yaml`. |
| `inputs` | The values for the call, by name. |
| `request` | The request to send: `method`, `path` (encoded, with the prefix of the base URL), `query`, `headers` and, if there is one, `body`. |
| `refused` | `true` instead of `request`: the consumer must not send anything. |

`query` lists the encoded `name=value` pairs. Compare them as a set, because their
order has no meaning. When it is empty the request has no `?`. Compare `body` as a
JSON value and not as text. A case without `body` has no body. `headers` lists what
section 5.4 asks for, in lower case; the consumer adds its own, such as the
credential.

Some inputs are numbers that binary64 rounds, such as `5.0000000000000001`. Read the
file as it is: a tool that rewrites JSON may round them before your code sees them.

## `http-answers.json` (spec section 5.4)

`statuses` is that of the contract. A case has a `status`, a `body` and the `class`
of the result. `body` is the text of the body, and `""` means that there is none.
`body_hex` replaces it where the bytes are not text. A `status` of `null` stands for
a request that got no whole answer.

## `returned-files.json` (spec section 5.5)

`limits` are the limits to set for the test: `files` of a call, `file_bytes` of one
file and `call_bytes` of all together. They are small on purpose.

| Field | Meaning |
|-------|---------|
| `ended` | `exited`, `timed-out` or `killed`. |
| `class` | The class of the exit code. |
| `stdout` | `json` or `unreadable`. |
| `all_writers_ended` | `false` when a process that the program started may still write. |
| `entries` | What is in the directory: `name`, `kind` (`file`, `symlink`, `directory` or `fifo`), and for a file its bytes as `hex` and, unless it is 1, the number of its `hard_links`. |
| `files` | The outcome when files are returned, possibly none. |
| `refused` | `true` instead of `files`: the outcome is a refusal, whose text is up to the runtime. |

The cases with `files` assume a runtime that accepts all four types and checks no more
than the minimum of section 5.5. Most of their files are only the first bytes of a
picture or a video. A runtime MAY accept fewer types and MAY check more, so when it
refuses such a case for that reason, this is not a failure. The consumer SHOULD list
these cases with the reason. A case with `refused` holds for every runtime.

A process that changes a file while the runtime copies it cannot be put into a table.
A consumer needs its own test for that.
