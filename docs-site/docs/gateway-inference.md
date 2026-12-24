---
title: AI Gateway inference
description: How to send one request to a model through the AI Gateway of Prisma AIRS with scm, and what its answer, its cost and its errors mean.
---

# AI Gateway inference

`scm airs gateway inference` sends one request to a model through your AI Gateway and shows the answer. Use it to test a gateway from end to end, with the key and the address that your applications use. The [command reference](commands/airs.md) has every flag.

```sh
printf 'Name three rivers in Peru.' | scm airs gateway inference chat --model @search/small --prompt-file -
```

**Each request can be billed** by the provider of the model. `scm` sends it once and never again by itself.

## Before the first request

The gateway does not accept the login of `scm`. It needs an API key of its own, and has an address of its own. Save both once in the [registered tenant](tenants.md#settings-for-scanning-and-inference):

```sh
scm tenant update lab --inference-api-key-prompt --inference-endpoint https://gateway.example/v1
```

- The endpoint usually ends in `/v1`. `scm` adds the rest, such as `/chat/completions`. If the gateway answers with HTTP 404 or 405, look at the endpoint first.
- The key goes to this address only, also if the gateway sends a redirect. The access token and the client secret of the tenant never go there.
- Only these commands use the key. [`scm doctor`](doctor.md) does not check it.

## The commands

| Command | API | What it takes |
|---|---|---|
| `chat` | `/chat/completions` | A prompt, `--max-tokens`, `--stream` |
| `responses` | `/responses` | A prompt, `--max-tokens`, `--stream` |
| `messages` | `/messages` | A prompt, `--max-tokens`, which this API requires, and `--system` |
| `count-tokens` | `/messages/count_tokens` | A prompt and `--system`. It shows how many input tokens they are |
| `embeddings` | `/embeddings` | A text, `--dimensions` and `--encoding` |
| `decisions` | `/decisions` | Only `--file`, with [typed questions](#decisions) |

- **`--model`** has no default. It takes [the name that your gateway uses](#the-name-of-a-model).
- **The text** is an argument, or comes from `--prompt-file <path>`, with `-` for standard input. For `embeddings` the flag is `--text-file`. Other users of the machine can see the arguments of a command, so do not put anything private there. That is also true for `--system`.
- **`responses`** sends `store: false`, so that the service does not keep the answer. Only a file can say otherwise.
- **`--timeout <seconds>`** is 600 unless given, and at most 3600. The other commands of `scm` give up after a minute, but a model can take longer, and an answer that nobody waited for can be billed all the same.
- **`--dry-run`** shows the request and its address, and sends nothing. It does not show the key. It does show the prompt.

### The name of a model

It is `@<provider>/<model>`:

- `<provider>` is the slug of a [provider](gateway.md#providers) in the workspace of the API key. `scm airs gateway providers list --workspace web` shows it.
- `<model>` is the slug of a model of its integration. `scm airs gateway integrations list-models <integration>` shows it.

So `@search/small` is the model `small` of the provider `search`. In a YAML file, the name needs quotes, because it starts with `@`.

This form was not tried with a real gateway. `scm` sends the name as you give it, so if the gateway does not know it, ask whoever set the gateway up.

### An answer in parts

With `--stream`, `chat` and `responses` show the text while the model writes it:

```sh
scm airs gateway inference chat --model @search/small --stream --prompt-file question.txt
```

The end is the same as without it: the same text, the same messages and the same exit code.

- **It works only with `--output pretty`,** which you get without `--output`. For JSON, leave out `--stream`.
- **The last words can be a little late.** `scm` waits until it is sure that no secret starts there. A long text in base64 is shown only when it has ended.
- **If the answer breaks off,** the text that has arrived stays on the screen, and the exit code is 1. The request may have been billed. The error says if tool calls had arrived too, which are not shown. The exit code is also 1 if the disk is full, or if a program such as `head` stops reading before the end.
- **If you stop it with Ctrl-C,** the text stays too, but the exit code is 130. The request may have been billed.
- **`responses` sends the whole answer again at its end.** If that is not the text that arrived before, `scm` shows it too, under `The whole answer:`, and the exit code is 1.
- **If `responses` sends a kind of event that `scm` does not know,** the answer goes on. A message at the end says that the answer may have more than what is shown. `scm` does not show what was in the event. The exit code stays 0 if the text is that of the whole answer.
- **Something else that `scm` cannot read breaks the answer off,** such as a new kind of item in an event that it knows.
- **`--timeout` is for the whole answer,** with every pause in it.
- **A file needs the flag too.** `scm` refuses `stream: true` or `stream_options` in a file without `--stream`, and `stream: false` or an `n` over 1 with it.

### A whole request

`--file <path>` takes the whole request of the API, in YAML or JSON. That is how you send several messages, tools, pictures or a temperature. It takes the place of the text, `--model` and every other flag that describes the request.

```yaml
model: "@search/small"
temperature: 0.2
messages:
  - role: system
    content: Answer in one sentence.
  - role: user
    content: Why is the sea salty?
```

`scm` checks the file before it sends anything. For `chat`, `responses` and `embeddings` it refuses a field that it does not know, so a very new one may not work yet.

A file can have credentials for others, such as the token of an MCP server or the signature in the address of a picture. The gateway gets them, and `scm` hides them in `--dry-run` and in the answer. It knows them by the name of their field, such as `authorization_token` or `api_key`, and by their place in an address. It cannot know one in a prompt, in the schema or input of a tool, or in a field with another name, so those are shown.

### Many embeddings

`scm` can read an answer with at most 800,000 JSON values, such as 250 embeddings of 3072 numbers. If a file for `embeddings` has so many texts that the answer could be larger, `scm` refuses it before anything is sent. Without `dimensions` it counts 4096 numbers for each text. Set `encoding_format: base64` in the file, which has room for far more, or send fewer texts.

### Decisions

`decisions` asks a model typed questions about a text, the `state`. The answer has a value for each question, not a text.

```yaml
model: "@search/small"
state: The parcel arrived two days late, but nothing was broken.
questions:
  is_late:
    type: noul
    instructions: Did the parcel arrive late?
  mood:
    type: choice
    instructions: How does the customer feel?
    criteria: [happy, neutral, angry]
```

A question has the type `noul` (the answer is a number), `choice` or `score`. The last two also have a confidence. If a question has no answer, the exit code is 1.

## Reading the answer

- **`pretty` and `table` show the text of the model**, with its lines, and a line for each tool that it wants to call. Control characters are shown as text, such as `\u{1b}`, so that no answer can change your terminal. If there are several choices, each has a heading.
- **`--output json` is the whole answer** of the gateway, with its token usage. A message says so if the text is not everything, for example if there is reasoning, sound or a citation too.
- **`embeddings`** shows only how many numbers each embedding has. JSON has the numbers.
- **Secrets of the registered tenant are hidden** in the answer with every `--output`.

HTTP 200 does not mean that the answer is whole. In these cases `scm` shows what there is, and then exits with 1:

- It was cut at the maximum number of tokens, or is not finished.
- The model failed or refused, or a content filter stopped it.
- It has neither a text nor a tool call, or fewer choices than the `n` of the request.
- A guardrail of the gateway failed, but lets the answer through (HTTP 246).

If a guardrail refuses the request or its answer (HTTP 446), there is only an error.

## After an error

If the error says that the request `may have been billed`, it may have reached the model. That is so after a timeout, a lost connection and Ctrl-C, after every error of the gateway, because nobody says when the gateway bills, and if the answer could not be written, for example to a full disk. An error with exit code 1 or 2 and without these words means that nothing was sent.

If a signal such as Ctrl-C stopped `scm` (exit code 130 or 143), the request may have been sent even without these words: without `--stream`, `scm` stops at once while the answer is written and says nothing.
