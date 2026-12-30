# Vision

What we are building, and the rules every change is judged against. Read this before planning or
building anything. When older docs or decisions disagree with it, raise it with the maintainer.

## Goal Cup in one page

Goal Cup is a hackathon where the agent builds. Edition 01 is run by
[Agent Community](https://agentcommunity.org). The event site is
[agentcommunity.org/goalcup](https://agentcommunity.org/goalcup). Its rules page,
https://agentcommunity.org/goalcup/rules, is the contract and wins over anything in this repository.
[docs/RULES.md](docs/RULES.md) is the technical detail behind it.

- **One prompt, one agent, up to 168 hours.** A participant prepares harness, model and tools, writes
  one goal, and steps back. After the start, people may only send "keep going".
- **One root agent in one harness per entry.** It may start its own subagents, as many as it likes.
- **Start window:** date and length in [RULES](docs/RULES.md#timeline). Every entry gets its own
  168 hours from its start.
- **A fresh product from scratch.** The repository is public from the start and ends under the MIT
  licence.
- **Two short videos:** an intent video in the first 24 hours of the run and a demo at its end
  (RULES).
- **Free, online, bring your own harness and your own key.** Solo, as a team or as a company.
- **Judged by humans.** The judges read the prompt, not only the product.

Goal Cup Proxy records each run. The record shows the rules held, and the runs are the research.

## The seven points

1. **Record every model call** the harness makes, to any provider, for the whole run.
2. **Record every subagent,** however many and however long.
3. **Never block or slow the harness.** If something cannot be recorded, note a gap and keep going.
4. **Never record secrets.**
5. **Upload everything,** so the server can rebuild the full story by ID and time.
6. **Tell the participant plainly** what was recorded.
7. **Work with the harnesses people actually use,** run the way they use them.

## How we build

- **Less code.** Fewer places for things to break. Cut before you add.
- **No caps of our own** on subagents, calls or bytes. If a limit is needed, it guards a real cost,
  and it says so.
- **No backward compatibility before the cup release.** Every run before it is test data. From the
  cup release on, a release reads what an earlier one wrote ([AGENTS](AGENTS.md#hard-rules)).
- **Ready one week before the start window opens.**
- **Test it the way people will use it.** Ask for subagents in the prompt; never force them by config.
