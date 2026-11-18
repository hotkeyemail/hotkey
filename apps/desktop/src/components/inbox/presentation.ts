export const senderName = (sender: string) => sender.split(" · ")[0];
export const initials = (sender: string) =>
  senderName(sender)
    .split(" ")
    .map((part) => part[0])
    .slice(0, 2)
    .join("");
export const timeLabel = (id: number) =>
  ["10:42", "09:18", "Yesterday", "Yesterday", "Mon", "Mon", "Sun", "Sun"][id % 8];
