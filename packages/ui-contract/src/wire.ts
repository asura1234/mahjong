export type Suit = 'Wan' | 'Tong' | 'Tiao';
export type Wind = 'East' | 'South' | 'West' | 'North';
export type Dragon = 'Red' | 'Green' | 'White';
export type Animal = 'Cat' | 'Rat' | 'Rooster' | 'Centipede';

export type Flower =
  | 'Spring'
  | 'Summer'
  | 'Autumn'
  | 'Winter'
  | 'Plum'
  | 'Orchid'
  | 'Bamboo'
  | 'Chrysanthemum'
  | { readonly Extra: number };

export type JokerSlot =
  | 'General'
  | { readonly SuitRestricted: Suit }
  | 'HonorRestricted'
  | { readonly Specific: number };

export type TileKind =
  | { readonly Suited: { readonly suit: Suit; readonly rank: number; readonly red?: boolean } }
  | { readonly Wind: Wind }
  | { readonly Dragon: Dragon }
  | { readonly Flower: Flower }
  | { readonly Animal: Animal }
  | { readonly Joker: JokerSlot };

export interface TileRef {
  readonly handle: number;
  readonly kind: TileKind;
}

export interface ExactRatio {
  readonly num: number;
  readonly den: number;
}

export type MeldKind =
  | 'Chi'
  | 'Pong'
  | 'OpenKong'
  | 'ConcealedKong'
  | 'AddedKong'
  | 'SpecialSingleKong'
  | 'BonusExpose';

export interface VisibleMeld {
  readonly id: number;
  readonly kind: MeldKind;
  readonly tiles: readonly (TileKind | null)[];
  readonly from: number | null;
}

export interface Meld {
  readonly id: number;
  readonly kind: MeldKind;
  readonly tiles: readonly TileKind[];
  readonly claimed_tile: TileKind | null;
  readonly from: number | null;
  readonly concealed: boolean;
}

export interface VisibleDiscard {
  readonly tile: TileKind;
  readonly claimed: boolean;
  readonly riichi_declaration: boolean;
}

export interface RevealedTile {
  readonly kind: TileKind;
  readonly reason: string;
}

export interface PublicSeat {
  readonly seat: number;
  readonly active: boolean;
  readonly score: number;
  readonly concealed_count: number;
  readonly melds: readonly VisibleMeld[];
  readonly discards: readonly VisibleDiscard[];
  readonly revealed: readonly RevealedTile[];
  readonly declared: readonly string[];
  readonly missing_suit: Suit | null;
}

export interface SeatRestrictions {
  readonly missing_suit: Suit | null;
  readonly in_furiten: boolean;
  readonly missed_win_pass: boolean;
  readonly post_chi_forbidden: TileKind | null;
  readonly declared: readonly string[];
  readonly riichi_locked: boolean;
  readonly arrange_edits_remaining: number | null;
}

export interface HandLayout {
  readonly rows: readonly (readonly number[])[];
}

export type LayoutEdit =
  | { readonly Move: { readonly tile: number; readonly row: number; readonly gap: number } }
  | { readonly Split: { readonly after: number } }
  | 'Merge';

export type KongArg =
  | 'Unspecified'
  | { readonly Open: readonly [number, number, number] }
  | { readonly Concealed: readonly [number, number, number, number] }
  | { readonly Added: readonly [number, number] }
  | { readonly SpecialSingle: number };

export type Action =
  | { readonly Exchange: readonly [number, number, number] }
  | { readonly ChooseMissingSuit: Suit }
  | 'Draw'
  | { readonly ExposeFlower: number }
  | { readonly ExtractBonus: number }
  | { readonly Discard: number }
  | { readonly Chi: readonly [number, number] | null }
  | { readonly Pong: readonly [number, number] | null }
  | { readonly Kong: KongArg }
  | { readonly ChooseKongReplacement: 'Single' | 'ExposeTwo' }
  | { readonly WinKongCandidate: 'First' | 'Second' }
  | 'Win'
  | 'FlowerWin'
  | 'OpeningWin'
  | 'Pass'
  | { readonly Riichi: number }
  | {
      readonly Declare: {
        readonly kind: string;
        readonly discard: number | null;
        readonly exposed_tiles: readonly number[];
      };
    }
  | { readonly Arrange: LayoutEdit }
  | 'EndTurn';

export interface DecisionKey {
  readonly game: string;
  readonly hand: number;
  readonly branch: number;
  readonly window: number;
  readonly seat: number;
  readonly decision: number;
}

export interface OfferedTile {
  readonly source: string | { readonly Declaration: string };
  readonly from: number;
  readonly kind: TileKind | null;
}

export interface ViolationPlan {
  readonly rule: string;
  readonly code: string;
  readonly penalty: {
    readonly payer: string | { readonly Seat: number };
    readonly recipients: string | { readonly Seat: number };
    readonly amount: Readonly<Record<string, unknown>>;
    readonly timing: string;
  };
  readonly recovery: 'RetrySameObligation' | 'ForfeitClaim' | 'EndHand';
}

export type Ruling =
  | { readonly Impossible: string | { readonly RestrictedBy: string } }
  | 'Legal'
  | { readonly Punishable: ViolationPlan };

export type RawPhase = 'Setup' | 'Draw' | 'Discard' | 'DiscardClaims' | 'RobKong' | 'Settlement';

export type SessionPhase =
  | 'opening_bonus'
  | 'exchange'
  | 'missing_suit'
  | 'draw'
  | 'discard'
  | 'response'
  | 'rob_kong'
  | 'settlement'
  | 'finished';

export type SortPlan = 'Manual' | 'OpeningOnly' | 'Automatic' | 'PolicyWithFallback';

export interface DiceRoll {
  readonly dice: readonly number[];
  readonly sum: number;
}

export interface DrawnSlotInfo {
  readonly handle: number;
  readonly row: number;
  readonly slot: number;
  readonly row_count: number;
  readonly is_lower_row: boolean;
}

export type VisibleEvent =
  | { readonly OwnDeal: readonly TileRef[] }
  | { readonly PublicDeal: { readonly seat: number; readonly count: number } }
  | { readonly OwnDraw: TileRef }
  | { readonly OtherDraw: { readonly seat: number; readonly revealed: TileKind | null } }
  | { readonly Offered: OfferedTile }
  | { readonly Arranged: Readonly<Record<string, unknown>> }
  | { readonly Public: Readonly<Record<string, unknown>> }
  | { readonly Private: Readonly<Record<string, unknown>> };

/** Opponent seat index in 3-seat or 4-seat games (relative to human seat 0). */
export type OpponentSeat = 1 | 2 | 3;

/** Number of tiles selected for Sichuan opening tile exchange. */
export const EXCHANGE_TILE_COUNT = 3;

export type CallButtonKind = 'chi' | 'pong' | 'kong' | 'win' | 'pass';

export function matchesCallKind(action: Action, kind: CallButtonKind): boolean {
  if (kind === 'pass') {
    return action === 'Pass';
  }
  if (kind === 'win') {
    return (
      action === 'Win' ||
      action === 'FlowerWin' ||
      action === 'OpeningWin' ||
      (typeof action === 'object' && 'WinKongCandidate' in action)
    );
  }
  if (typeof action !== 'object') {
    return false;
  }
  if (kind === 'chi') {
    return 'Chi' in action;
  }
  if (kind === 'pong') {
    return 'Pong' in action;
  }
  return 'Kong' in action;
}
