# Opening a conversation waits for less

Date: 2026-11-24

The user found a long delay between selecting a message and seeing it, after the reader began
building the next conversation out of sight. This supersedes the 800 ms cap and the blanket
120 ms settle in [reader builds nearby conversations ahead](0078-reader-builds-nearby-conversations-ahead.md).
Only stepping with next and previous rests 120 ms before building, because that is where a held key repeats;
a click, an undo or an alert opens its conversation at once. Neighbours already held stay, but no
new one starts while a conversation is being opened, so it does not share the network with
them. The wait for a conversation's images is capped at 300 ms: an image that arrives later can
push the page down after it is shown, which is accepted in exchange for opening promptly. The
cap is `SWAP_CAP_MS` and can move if layout shifts prove more noticeable than the wait.
