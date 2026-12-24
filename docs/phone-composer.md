# Send from the phone

Tap **Send** and the message goes. It is saved on the phone first and stays in
the editor until the computer has it.

Open the latest messages before sending. If someone replies on the
computer or switches the provider meanwhile, the phone keeps
your draft. Tap **Refresh**, read the new messages and decide whether
to send it. A server that cannot identify the destination needs an
update before the phone can send.

## Write a long prompt

Tap the corners button in the prompt for a full-screen page. Return starts a
new line. The same place at the top left goes back to the chat with your text
kept, and the arrow at the top right sends it.

While an agent works through a to-do list, the current step and the count sit
above the prompt. Tap it to open the list.

## Pick up where you left off

After a restart the app finds the computer by itself. Open the same
conversation. Your unsent text and files
return to the composer. Nothing goes to a provider when you reconnect.
To share text with the computer, choose **Prompts > Save for later**.
Open **Project drafts** on either device to use that copy.

If you were editing a project draft, open **Prompts > Project drafts**
in the original conversation and tap **Resume edit**. Your message in
the composer stays separate. **Save changes** updates the original
revision. If that revision is missing from this page, **Save a copy**
keeps your edit and leaves the computer's version alone. Use **Discard
edit** and confirm to drop just the unfinished phone edit. **Undo edit**
applies to the project draft on the computer.

<img src="../remote/phone/recover-list.png" width="300" alt="Resume edit on this phone above the computer's project drafts"> <img src="../remote/phone/recover-edit.png" width="300" alt="Recovered offline edit with Save a copy available">

The phone saves after 400 ms without typing, on Back and when the app
loses focus. A sudden exit before a save can lose the last keystrokes.
Each paired workspace can recover up to 32 conversations, each with one
message and one unfinished project edit. Each text field holds up to
128 KiB. Drafts have a 12 MiB storage limit. Queues have a separate
24 MiB limit. These limits include file references. The attachments
themselves live in separate files.

A phone paired by QR saves the draft before handing it to the computer.
A failed save stops the send.
Keep the editor open and save a copy on the computer when connected.
If the app closed while sending, refresh the conversation
before trying again. The computer may already have received it.

Manual connections keep drafts for the session. View access cannot
restore private drafts. Confirming **Discard drafts and disconnect**
removes the phone copies and queued follow-ups. Closing the app lets
you return later with a new QR code.

## Send a photo or file

With control access, open the latest messages and tap **+**
beside the editor. Choose **Files** or **Photos**. If Photos can't
convert an image, tap **Choose originals** and select it again.
HEIC originals travel as files. The agent needs a tool that can read them.
Photos may include location data. Check the sharing options in Photos.

Review the names and sizes. **Remove** drops one copy. Tap **Back**,
add a message and choose **Send** or **Queue**. The phone keeps a copy
of each selection, so editing the source later won't change what goes
out. A failed selection leaves earlier files alone.

You can attach 16 files totaling up to 50 MiB. Each image can be up to
10 MiB. The phone allows 256 MiB of selections across the workspace.
**Prompts › Save
text only** shares the words with the computer and keeps the complete
draft on the phone. Files in both the composer and the queue survive
a restart after pairing again with the same control workspace.

If delivery is uncertain, refresh and check the conversation. If a
queued copy is missing, use **Take back**, remove it and choose the file
again. The phone won't send the message without its attachments.

## Rewind after sending

From the latest messages, tap **Branches**. Check the prompt and tap
**Rewind last turn**. If the provider is still working and you can
cancel the turn, the button reads **Stop and rewind**. The new chat
starts just before that prompt. No follow-up is sent. Open **Branches**
again to find the original chat, its draft and any paused follow-ups.

This needs control access and an updated gateway. An interrupted
connection can leave the outcome uncertain. Check the branch list
before trying again. Rewind cannot recall a request from a provider
or reverse changes to files.

## Follow another agent

Tap **Agents** to see the [parent and its children](delegation.md#on-iphone).
Opening this list pauses queued follow-ups. Collapse a group to keep
its activity count visible. Tap a chat to see the current turn and its
own draft. If you have permission, **Stop** cancels that turn. The
other agents keep working. To return to the same page without switching
chats, tap **Back**.

## Review a tool without losing a draft

On a run started through your phone connection, the latest messages
show tool progress and the tail of any streaming reply. Open **Review
tool request** to read the prompt, thread number and requested action.
Choose **Allow once** or **Decline**. **Back** keeps it pending. Neither
opening the request nor answering it sends your draft.

If the computer answered first, tap **Refresh**. A request that appears
while you are reading another one needs its own decision. The earlier
button cannot answer it. If the connection drops, check the latest
messages before making a new decision. Your computer may already have
received the first one.

The phone needs control access. For a separate gateway,
see [Review a tool request](../remote/README.md#review-a-tool-request).

## Queue a follow-up

With control access, open the latest messages. While a reply is coming
in, type and tap **Queue**. You can keep writing. **Send now** stops the
reply and sends the first one in line. The arrow back brings the newest
follow-up into the editor without stopping the reply. If the editor
already has text or files, the queue pauses and your draft stays put.

Tap the count to pause and see the order. Use **Earlier** or **Later**
to move a message. Tap **Edit** to change the text in place. **Save changes**
keeps its files and position. **Back** cancels your edit. To change the
files too, use **Take back** with an empty composer.

Return to the chat and tap **Resume** when ready.

Leaving the chat, switching apps, losing the connection or stopping
a reply pauses delivery. After a failed turn, check the transcript
before resuming.

### When another device sends first

Tap **Refresh** and read the latest messages. If the queue belongs to an
earlier turn, **Review** replaces **Resume**. The same thing happens when
the provider, model or folders change, or someone edits or undoes a
message, including one inherited from a parent thread.

1. If you're already typing, **Send draft** sends only what's in the
   editor. The queue stays paused.
2. With the editor empty, tap **Review** and **Take back** on the
   message you want. Check its text and attachments in the editor.
3. Tap **Send draft** to send this message. The rest stay paused. Once the queue is empty the button reads **Send**.

Check the conversation before retrying a message when the connection
drops during delivery. A missing receipt can mean a message arrived.

A phone holds up to eight follow-ups per chat in up to 16 chats. After
a restart, pair by QR with the same workspace to recover them paused.
The app saves the text, files and destination in its private storage. It does
not save the connection grant there. Disconnect discards the queues.
A manual connection keeps them only for that session. To share a
prompt across devices, use **Save for later** instead.

## Decisions

- Send at once. An earlier version waited three seconds with an Undo. Taking a
  message back is what Stop, Rewind and the queue are for.
- Save queues and drafts together in one private file per paired
  workspace. A single rename moves text and attachment references
  together when you queue or take back a message. The app reads back
  the new file and checks both parts against any old files before
  removing either original. A conflict or unreadable file stops the
  migration. The connection grant stays in memory.
- Check the exact conversation and provider at the gateway before
  starting a turn, including a plain text send.
- Edit a paused item in a separate text field. Check the original
  message, thread, position and delivery target before replacing its
  text. Keep the original in the queue and the edit on screen if
  saving fails. Ignore callbacks from earlier editor sessions.
- Match send acknowledgments to the thread, text and ordered files. A
  response for an earlier draft must never erase a changed selection.
- Share the prompt size limit and the command names with the desktop.
  The mobile gateway starts a provider for each message. Keep `/brain`
  and `/github` in the editor and direct the user to the computer for
  those local commands.
- Give the transcript ownership of its refresh deadline. A prompt search
  or a visit to the branch list used to cancel the next live refresh even
  after returning to the conversation. Pause polling while browsing and
  resume it on return. Reset the timer on a new transcript.

This applies to messages entered in the phone composer. Resend on branch
and Regenerate on branch remain separate operations. Once a message
reaches the computer, Stop can interrupt a run. It cannot retract a
message or undo file changes.

## Checks

Run `cargo test --locked -p omarchycode-phone`. The simulator walkthrough
left the suite on December 13, 2026 (see
[phone and two-machine checks](../remote/README.md#phone-and-two-machine-checks));
the results below come from its last runs. It used temporary projects and
a loopback gateway. The interaction test compared conversation history
before and after canceled sends, then checked for one new prompt and one
reply. The second provider kept a turn open so the test could stop it from
the computer while the phone showed Prompts.

The recovery check stopped the gateway while editing, restarted the app
and paired after a competing change. It checked two conversations,
canceling a discard, keeping both versions and a second restart with the
composer still focused. It then disconnected and checked the original
messages and prompt history. A draft check covered the conflict while the
editor was open. The
[recovery record](phone-recovery-checks.json) separates the simulator
from the physical iPhone checks.

In the three-client test,
the phone saved a shared draft, then kept a new message private through
a restart. After a failed sync and a route change, **Project drafts**
showed both offline edits. Removing one on the Mac left a single version.
Undo restored the pair. When a deletion raced a new edit, the newer text
survived on all three clients. The phone read the list again after each
change. The test used the iOS simulator and the installed builds on
Omarchy and Mac. No messages or catalog prompts were created.

On December 13, 2026 the iPhone 18 Pro Max simulator on iOS 27.2
passed all ten focused scenarios. The agent check
used the installed Omarchy gateway. It stopped one child, watched a second
finish and checked two drafts while switching chats. The
[test record](phone-recovery-checks.json) identifies each build.
All 53 phone tests passed on Linux and Apple Silicon, including storage
failure, interrupted migration and releasing a previous Send now button
after the draft changed.

We also sent two different messages for the same chat revision through
independent gateways. In [20 races on each computer](phone-delivery.json),
each pair produced one prompt in the catalog and one provider call.
Replaying the accepted request after discarding its receipt produced
no duplicate. Neither computer accepted a send based on a reply that
had since been edited or a provider configuration that had changed.

## Earlier checks

On December 12, 2026 all 23 phone tests passed on Linux and in the iOS 27.2
simulator, with files, queue, rewind and restart checks.
The [release record](phone-files-checks.json) includes the boundary tests.
Physical camera pairing, real network transitions and a
hardware keyboard still need device checks.
