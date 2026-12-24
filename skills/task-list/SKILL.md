---
name: task-list
description: Keep the task list the person sees over the prompt in BooCode. Use for any request with more than one step, to plan it, show progress and pick up the person's changes while you work.
---

# Task list

1. After a prompt with more than one step, call `add_tasks` before you start. One task per step, three to eight words each. Put anything longer in `detail`.
2. Set a task to `doing` when you start it and to `done` once you have checked the result. Call `update_tasks` each time.
3. Read the list it answers with. The person can add, change or remove tasks while you work, and the list counts, not your first plan.
4. Go on until every task is done. When only the person can move one, set it to `waiting`, say in one line what you need, and do the rest.
5. Tie a task to one of the project's goals with `goal` when it brings that goal closer. Add a goal only when the person asks for one.

Skip the list for questions and single steps. Do not copy the list into your reply.
