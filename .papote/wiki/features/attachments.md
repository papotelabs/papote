# Attachments

The person adds images and files to a message by pasting, dropping or the paperclip. An image is shown to the model; a file is saved in the conversation's working folder and the model is told its path. Part of [[Features]] and of [[Conversations]].

## Limits

| | Image | File |
|---|---|---|
| Types | PNG, JPEG, WebP, GIF (a model reads a GIF's first frame), told by the file's content, never by its name | Any other type |
| Size | 5 MiB each, 8000 pixels at most on a side; a longer side above 2576 px is shrunk | 50 MiB each |
| Count | 8 per message | 20 per message |
| What the model gets | The image itself, when the conversation's model can read images (else the composer refuses: "<Provider> cannot read images") | The path, in the message's text; the agent reads it with its own file tools |

## What the person sees

- Attachments show as thumbnails and chips under the composer until sent; the person may remove one before sending.
- A draft lives in memory only, so a reload empties it.
- An attachment that no sent message names is dropped at the next start once older than 24 hours.
- A workspace with no folder refuses a file.
- A file is placed under `.papote/attachments` in the working folder, in a subfolder for the conversation.
