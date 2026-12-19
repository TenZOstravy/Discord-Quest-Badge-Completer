import { randomString } from '@/utils/random-string';
import gameListData from '../assets/ready-games.json';
import type { Game } from '@/types/types';

/**
 * Returns the 100 bundled ready-to-run games with fresh runtime state.
 * The bundled list is ordered; this order is also the order used by "Run All".
 */
export function loadReadyGames(): Game[] {
  return (gameListData as Game[]).map((game) => ({
    ...game,
    uid: randomString(),
    is_installed: false,
    is_running: false,
    executables: game.executables.map((executable) => ({
      ...executable,
      is_installed: false,
      is_running: false,
    })),
  }));
}

export const fakeGames = async (): Promise<Game[]> => loadReadyGames();
