export type OpponentSeat = 1 | 2 | 3;

export const SEAT_COUNT_3 = 3;
export const SEAT_COUNT_4 = 4;
export const OPPONENT_SEATS_3: readonly OpponentSeat[] = [1, 3];
export const OPPONENT_SEATS_4: readonly OpponentSeat[] = [1, 2, 3];
export const EXCHANGE_REQUIRED_COUNT = 3;
export const GOD_VIEW_WALL_PREVIEW_LIMIT = 24;
export const DISCARD_OPTIONS = [0, 15, 30, 45, 60, 90, 120] as const;
