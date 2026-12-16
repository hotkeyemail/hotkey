# Holding a list key rolls previews

Date: 2026-11-24

The user missed seeing each message pass while holding J or K, which the reader stopped doing
when it began building a conversation only after the selection rests. This refines
[opening a conversation waits for less](0081-opening-a-conversation-waits-for-less.md).

- **Preview from the list's own data.** While the selected conversation is not on screen and was
  not built ahead, the reader covers the conversation on screen with its subject, sender,
  avatar, time and snippet. No frame is built and nothing remote is requested for a row passed
  over, so the privacy and layout reasons for waiting still hold. The preview is hidden from
  assistive technology, and the conversation replaces it once it is on screen, which can
  change how the text looks.
- **Key repeat is not slowed.** A held list key keeps the system's repeat rate, and the
  reader's rest times stay at 120 ms and 110 ms. A throttle was tried and removed.
- **Build ahead in the direction of travel.** After stepping, the four conversations ahead are
  built instead of two either side, the same number as before. Stepping back builds the
  previous one afresh. With no direction known, as after a click, two either side are built.
