# 5. Costs

[Runbook](README.md) | Before: [4. Security](4-security.md) | Next: [6. Watching](6-watch.md)

## See where the money goes

![Spending: the month so far, each day, by subscription, and what jumped](../costs.webp)

1. **Costs**. It's read after the inventory.
2. Choose **Subscription**, **Service**, **Resource group**, **Resource** or a tag.
3. **What went up** compares with the same days last month. For the first three days of a month it says it's too soon.
4. **Copy as a table** pastes into Excel. The report **Cost by business unit** is for finance.

Azure's costs run a day or two behind. They're before tax and credits.

## Find out why a day cost more

**Jumps in the last days**, on the right, lists a service that cost far more than its usual day, with what may be behind it.
**What counts** sets how big a jump has to be. If nothing explains it, look at **History** for that day.

## Clean up what isn't used

![Clean-up: who to write to, and one disk opened with what to know before it goes](../clean-up.webp)

RuneCloud removes nothing. Ask first, because Azure can't tell why something is kept.

1. **Costs**, **Clean-up**.
2. **Write to them**, beside an owner. Change the message as you like.

![A message to one owner, listing what looks unused, where, why and what it costs](../letter.webp)

3. **Open in your mail program** or **Copy the message**, send it, then choose **I've sent it**.
4. When they answer, open each thing: **They say it can go**, **Keep, ask in 3 months**, **Keep, ask in a year**, or **It isn't theirs**.
5. After two weeks without an answer, it's at the top with a reminder ready.
6. For what can go, **Copy as a task** gives the list, who agreed and what to check first. Remove it with Terraform, or in the portal.

If nobody is named, open it for hints: what its tags say, who changed something there, who has access. **Savings report** shows what it came to.

## Make machines the right size

![Sizes: two machines that are too small, and three that could be smaller, with how busy one was](../sizes.webp)

**You need:** Reader or Monitoring Reader on the machines, and a week or more of use.

1. **Costs**, **Sizes**, **Read use**.
2. Choose **Plenty of room** for what people wait on, or **Less room** for what runs by itself.
3. Look at **Too small** first. Those are slow today.
4. Under **Make it smaller**, open one. Check the busy times against what its owner knows, like a month end.
5. If Terraform looks after it, change the size there. If not, **Copy the command** has the change, and the one that puts it back.

**The machine restarts** when its size changes, so agree on a time. What it saves is at list prices. With reservations or a savings plan you may save less, or nothing.
