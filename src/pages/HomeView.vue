<script setup lang="ts">
import { ref, computed, useTemplateRef, shallowRef, provide, nextTick, triggerRef, onMounted, onUnmounted } from 'vue';
// import gameListData from '../assets/gamelist.json';
import { onClickOutside, refDebounced, tryOnMounted } from '@vueuse/core';
import { useFuse } from '@vueuse/integrations/useFuse'
import { invoke } from '@tauri-apps/api/core';
import { randomString } from '@/utils/random-string';
import { GameActionsProvider, GameExecutable, type Game } from '@/types/types';
import IconVerified from '@/components/IconVerified.vue';
import { isEmpty } from 'lodash-es';
import GameExecutables from '@/components/GameExecutables.vue';
import { GameActionsKey } from '@/constants/constants';
import { path } from '@tauri-apps/api';
import { emit, listen, type UnlistenFn } from '@tauri-apps/api/event';
import { useFetchGameList } from '@/composables/fetch-gamelist';
import { UseFuseOptions } from '@vueuse/integrations';
import Fuse from 'fuse.js';
import { useGlobalState } from '@/composables/app-state';
import TimedNotification from '@/components/TimedNotification.vue';
import { loadReadyGames } from '@/services/fake-games';
import { getExecutableFilename, getExecutablePath, isValidExecutableName } from '@/utils/game-executables';


type DialogKey = 
    'none' | 
    'rpc_message_1'|
    'no_game_selected';;

// Game list from JSON file
// const gameDB = ref<Game[]>([]);

const {
    gameDB,
    isLoadingBundled,
    isLoadingDiscord,
    isLoadingGH,
    fetchGameList,
    isReadyGH,
    isReadyBundled,
    isReadyDiscord,
    allFetchDone,
} = useFetchGameList()
const { addLog } = useGlobalState();
const shouldShowNotificationContainer = computed(() => {
    return isLoadingGH.value || isLoadingDiscord.value || isLoadingBundled.value ||
           (isReadyGH.value || isReadyDiscord.value || isReadyBundled.value);
});

const dialogRef = useTemplateRef<HTMLDialogElement>('dialogRef');
const searchResultContainerRef = useTemplateRef<HTMLElement>('searchResultContainerRef')
const dialogMessage = ref('');
const isDialogOpen = ref(false);
const dialogKey = ref<DialogKey>('none')
const isConnectedToRPC = ref(false);
const isConnecting = ref(false);

// Search functionality
const searchQuery = shallowRef('');
const debouncedSearchQuery = refDebounced(searchQuery, 300)

const searchResultsIsOpen = ref(false);
const isOnSearchResults = ref(false);

// Game status
const currentlyPlaying = ref<string | null>(null);


onClickOutside(searchResultContainerRef, () => {
    searchResultsIsOpen.value = false;
})

// const searchResults = computed(() => {
//     if (!debouncedSearchQuery.value) return [];
//     const query = debouncedSearchQuery.value.toLowerCase();
//     return gameDB.value.filter(game =>
//         game.name.toLowerCase().includes(query) ||
//         game.aliases?.some(alias => alias.toLowerCase().includes(query))
//     );
// });

const COPYRIGHT_SYMBOL = '\u00A9';
const TRADEMARK_SYMBOL = '\u2122';
const REGISTERED_SYMBOL = '\u00AE';
const ignoredSymbols = [COPYRIGHT_SYMBOL, TRADEMARK_SYMBOL, REGISTERED_SYMBOL];
const ignoredSymbolsRegex = new RegExp(`[${ignoredSymbols.join('')}]`, 'g');
const fuseOptions = computed<UseFuseOptions<Game>>(() => ({
    fuseOptions: {
        // Prioritize name and aliases for searching, then lastly executables
        keys: [
            { name: 'name', weight: 0.7 },
            { name: 'aliases', weight: 0.2 },
            { name: 'executables.name', weight: 0.1 },
        ],
        getFn: (obj: any, path: string[] | string) => {
            const value = Fuse.config.getFn(obj, path);
            return typeof value === "string"
            ? value.replace(ignoredSymbolsRegex, "")
            : value;
        },
        isCaseSensitive: false,
        threshold: 0.5,        
        // A score of 0indicates a perfect match, while a score of 1 indicates a complete mismatch
        includeScore: true,
        includeMatches: false
    },
    resultLimit: 12,
    matchAllWhenSearchEmpty: false,
}));

const { results: searchResults } = useFuse(debouncedSearchQuery, gameDB, fuseOptions)

// Selected games list (preloaded with 100 ready-to-run apps)
const gameList = ref<Game[]>(loadReadyGames());
// const selectedGame = ref<Game | null>(null);
const selectedGameId = ref<string | null | undefined>(null);

const selectedGame = computed(() => {
    if (!selectedGameId.value) return null;
    const found = gameList.value.find(g => g.uid === selectedGameId.value);
    console.log('selectedGame computed - selectedGameId:', selectedGameId.value, 'found:', found);
    return found || null;
});

function closeSearchResults() {
    searchResultsIsOpen.value = false;
}
function openSearchResults() {
    searchResultsIsOpen.value = true;
}

// Function to add a game to the selected list
function addGameToList(game: Game) {
    if (!gameList.value.some(g => g.id === game.id)) {
        gameList.value.push({
            uid: randomString(),
            ...game
        });
    }

    closeSearchResults();
}

const forceRerenderKey = ref(0); 
// Function to remove a game from the selected list
function removeGameFromList(game: Game) {
    const gameId = game.uid;
    gameList.value = gameList.value.filter(game => game.uid !== gameId);
    if (selectedGame.value?.uid === gameId) { 
        // selectedGame.value = null;
        selectedGameId.value = null;
        forceRerenderKey.value++; 
    }
}

function selectGame(game: Game) {
    // selectedGame.value = game;
    selectedGameId.value = game?.uid;
    searchResultsIsOpen.value = false;
}

function canCreateDummyGame(game: Game | null) {
    if (!game) {
        return false;
    }
    // we can only create a dummy game if the game is not installed or game is not running
    return !game.is_installed
}

function canPlayGame(game: Game | null) {
    if (!game) {
        return false;
    }
    // we can only play a game if the game is installed and not running
    return (game.is_installed && !game.is_running) ?? false;
}

function isExecutableRunning(executable: GameExecutable) {
    // Check if the executable is running
    return executable.is_running ?? false;
}
function isGameExecutableInstalled(executable: GameExecutable) {
    // Check if the executable is installed
    return executable.is_installed ?? false;
}

function isGameInstalled(game: Game | null) {
    if (!game) {
        return false;
    }
    // we can only play a game if the game is installed and not running
    return game.is_installed ?? false;
}


// Create a dummy game
async function createDummyGame(game: Game | null, executable: GameExecutable) {
    if (!game) {
        return;
    }
    const gameUid = game.uid;
    const gameToInstall = gameList.value.find(g => g.uid === gameUid);
    const executableItem = gameToInstall?.executables.find(exe => exe.name === executable.name);
    if (gameToInstall && executableItem) {
        const payload =  { 
            path: executable.path,
            executable_name: executable.filename,
            path_len: executable.segments,
            app_id: gameToInstall.id,
        }
        console.log(payload);
        const result = await invoke('create_fake_game', payload)
        console.log('Game created:', result);
        gameToInstall.is_installed = true;
        executableItem.is_installed = true;
        return true;
    }
}


async function installAndPlay({game, executable}: {game: Game, executable: GameExecutable}) {
    if (!game) {
        return;
    }
    if (isRunAllActive.value) {
        addLog('warning', 'Run All is in progress. Stop it before playing games manually.');
        return;
    }
    const gameCreated = await createDummyGame(game, executable);
    if (gameCreated) {
        playGame({game, executable});
    } else {
        console.error('Failed to create game');
        addLog('error', 'Failed to create game');
    }
}
// Play game function
async function playGame({game, executable}: {game: Game, executable: GameExecutable}) {
    if (!game) {
        return;
    }
    if (isRunAllActive.value) {
        addLog('warning', 'Run All is in progress. Stop it before playing games manually.');
        return;
    }
    const gameUid = game.uid;
    try {
        console.log(`Playing game: ${gameUid}`);
        addLog('info', `Playing game: ${game.name}`);
        addLog('info', `Executable: ${executable.name}`);
        currentlyPlaying.value = game.id;
        // find the game in the list
        const gameToPlay = gameList.value.find(g => g.uid === gameUid);
        const executableItem = gameToPlay?.executables.find(exe => exe.name === executable.name);
        if (gameToPlay && executableItem) {
            const payload =  { 
                name: game.name,
                path: executable.path,
                executable_name: executable.filename,
                path_len: executable.segments,
                app_id: gameToPlay.id,
                exec_path: path.join(executable.path!, executable.filename!),
            } 
            await invoke('run_background_process', payload);
            gameToPlay.is_running = true;
            executableItem.is_running = true; 
        }
        // In a real app, this would invoke a Tauri command to launch the game
       
    } catch (error) {
        console.error('Failed to launch game:', error);
    }
}

// Stop playing
async function stopPlaying({game, executable}: {game: Game, executable: GameExecutable}) {
    if (!game) {
        return;
    }
    if (isRunAllActive.value) {
        addLog('warning', 'Run All is in progress. Use the Run All Stop button instead.');
        return;
    }
    console.log('Stopped playing game');
    const gameUid = game.uid;
    
    currentlyPlaying.value = null;

    const gameToPlay = gameList.value.find(g => g.uid === gameUid);
    const executableItem = gameToPlay?.executables.find(exe => exe.name === executable.name);
    if (gameToPlay && executableItem) {
        try {
            await invoke('stop_process', {
                exec_name: executable.filename!
            })
            addLog('info', `Stopped game process: ${game.name}`);
            addLog('info', `Stopped Executable: ${executable.name}`);
        } catch (error) {
            console.error('Failed to stop game process:', error);
            const errorMessage = (error instanceof Error) ? error.message : String(error);
            addLog('error', 'Failed to stop game process' + errorMessage);
            // Even if stopping fails, we still update the state
            gameToPlay.is_running = false;
            executableItem.is_running = false;
        } finally {
            gameToPlay.is_running = false;
            executableItem.is_running = false;
        }
    }
}

function getExecutables(game: Game) {
    return game.executables.map(exe => exe.name)
}

async function handleTestRPC(game: Game | null) {
    let state = isConnectedToRPC.value ? 'disconnect' : 'connect';

    console.log('Testing RPC for game:', game);
    if (!game && state === 'connect') {
        showDialog('no_game_selected');
        return;
    }
    if (state === 'disconnect' || isConnecting.value) {
        // await invoke('connect_to_discord_rpc_2', { app_id: "0", discord_state: "disconnect" })
        // invoke('connect_to_discord_rpc_3', {
        //     activity_json: JSON.stringify({
        //         app_id: selectedGame.value?.id
        //     }),
        //     action: 'disconnect',
        // })
        emit('event_disconnect');
        
        isConnectedToRPC.value = false;
        game!.is_running = false;
        currentlyPlaying.value = null;
        isConnecting.value = false;
        return;
    }
    showDialog('rpc_message_1');
}

async function continueRPCRisk(game: Game | null) {
    if (!game) {
        return;
    }
    const gameUid = game.uid;
    const gameToTest = gameList.value.find(g => g.uid === gameUid);
    if (gameToTest) {
        console.log('Testing RPC for game:', gameToTest);
        isConnecting.value = true;
        // invoke('connect_to_discord_rpc_2', { app_id: gameToTest.id, discord_state: "connect" })
        invoke('connect_to_discord_rpc_3', {
            activity_json: JSON.stringify({
                app_id: gameToTest.id,
            }),
            action: 'connect',
        })
        .then(() => {
            isConnectedToRPC.value = true;
            gameToTest.is_running = true;
            currentlyPlaying.value = gameToTest.id;
            isConnecting.value = false;
        })

        hideDialog();
    }
}

function handleSearchBlur() {
    setTimeout(() => {
        if (!isOnSearchResults.value) {
            searchResultsIsOpen.value = false;
        }
    }, 200);
}

function showDialog(message: DialogKey) {
    isDialogOpen.value = true;
    dialogMessage.value = message;
    dialogKey.value = message;
    if(!isEmpty(message)) {
        dialogRef.value?.showModal();
    }
}

function hideDialog() {
    dialogRef.value?.close(); 
    dialogMessage.value = '';
    isDialogOpen.value = false;
}


// ---------------------------------------------------------------------------
// Run All: opens every game in the list in order, waits, closes it, then next
// ---------------------------------------------------------------------------
type RunAllState = 'starting' | 'running' | 'done' | 'error' | 'cancelled' | 'finished';

interface RunAllGameSpec {
    uid: string;
    app_id: string;
    name: string;
    path: string;
    executable_name: string;
}

interface RunAllProgress {
    uid: string;
    app_id: string;
    name: string;
    index: number;
    total: number;
    completed: number;
    errors: number;
    cancelled: boolean;
    state: RunAllState;
    message?: string | null;
}

const isRunAllActive = ref(false);
const runAllDelaySec = ref(6);
const runAllCurrentIndex = ref(0);
const runAllTotal = ref(gameList.value.length);
const runAllCompleted = ref(0);
const runAllErrors = ref(0);
const runAllMessage = ref('');

const runAllProgressPercent = computed(() => {
    if (runAllTotal.value === 0) return 0;
    return Math.min(100, Math.round((runAllCompleted.value / runAllTotal.value) * 100));
});

function findBatchGame(uid: string) {
    return gameList.value.find(game => game.uid === uid);
}

function markGameRunningState(uid: string, running: boolean, installed = true) {
    const game = findBatchGame(uid);
    if (!game) return;
    const preferred = getPreferredExecutable(game);
    game.is_installed = installed;
    game.is_running = running;
    if (preferred) {
        preferred.is_installed = installed;
        preferred.is_running = running;
    }
}

function getPreferredExecutable(game: Game) {
    return game.executables.find(exe =>
        exe.os !== 'linux' && exe.os !== 'darwin' && exe.os !== 'android' && exe.os !== 'ios'
        && isValidExecutableName(exe.name)
    ) ?? game.executables[0];
}

function buildRunAllSpecs(): RunAllGameSpec[] {
    const specs: RunAllGameSpec[] = [];
    for (const game of gameList.value) {
        const executable = getPreferredExecutable(game);
        if (!executable) continue;
        specs.push({
            uid: game.uid ?? game.id,
            app_id: game.id,
            name: game.name,
            path: getExecutablePath(executable),
            executable_name: getExecutableFilename(executable),
        });
    }
    return specs;
}

function handleRunAllProgress(progress: RunAllProgress) {
    runAllTotal.value = progress.total;
    runAllCompleted.value = progress.completed;
    runAllErrors.value = progress.errors;

    switch (progress.state) {
        case 'starting':
            runAllCurrentIndex.value = progress.index;
            runAllMessage.value = `Preparing ${progress.index}/${progress.total}: ${progress.name}`;
            markGameRunningState(progress.uid, false, true);
            break;
        case 'running': {
            runAllCurrentIndex.value = progress.index;
            const game = findBatchGame(progress.uid);
            markGameRunningState(progress.uid, true, true);
            currentlyPlaying.value = game?.id ?? null;
            runAllMessage.value = `Running ${progress.index}/${progress.total}: ${progress.name}`;
            addLog('info', `[${progress.index}/${progress.total}] Running: ${progress.name}`);
            break;
        }
        case 'done':
            markGameRunningState(progress.uid, false, true);
            currentlyPlaying.value = null;
            addLog('info', `[${progress.index}/${progress.total}] Closed: ${progress.name}`);
            break;
        case 'error':
            markGameRunningState(progress.uid, false, true);
            currentlyPlaying.value = null;
            addLog('error', `[${progress.index}/${progress.total}] Failed: ${progress.name}${progress.message ? ` - ${progress.message}` : ''}`);
            break;
        case 'cancelled':
            markGameRunningState(progress.uid, false, true);
            currentlyPlaying.value = null;
            runAllCurrentIndex.value = progress.index;
            runAllMessage.value = `Cancelling: ${progress.name}...`;
            addLog('warning', `[${progress.index}/${progress.total}] Cancelled: ${progress.name}`);
            break;
        case 'finished':
            isRunAllActive.value = false;
            currentlyPlaying.value = null;
            for (const game of gameList.value) {
                game.is_running = false;
                for (const exe of game.executables) exe.is_running = false;
            }
            runAllCurrentIndex.value = progress.index;
            runAllMessage.value = progress.message ?? `Finished ${progress.completed}/${progress.total} games.`;
            addLog(progress.cancelled ? 'warning' : 'info', progress.message ?? 'Run All finished.');
            break;
    }
}

async function startRunAll() {
    if (isRunAllActive.value) return;
    const specs = buildRunAllSpecs();
    if (specs.length === 0) {
        addLog('error', 'No games available to run. Add games to the list first.');
        return;
    }

    const delayMs = Math.max(0, Math.round((Number(runAllDelaySec.value) || 0) * 1000));
    isRunAllActive.value = true;
    runAllTotal.value = specs.length;
    runAllCompleted.value = 0;
    runAllErrors.value = 0;
    runAllCurrentIndex.value = 0;
    runAllMessage.value = `Starting run of ${specs.length} games...`;
    addLog('info', `Run All started: ${specs.length} games, waiting ${delayMs} ms per game.`);

    try {
        await invoke('run_all_games', {
            games: specs,
            delay_ms: delayMs,
        });
    } catch (error) {
        const errorMessage = error instanceof Error ? error.message : String(error);
        addLog('error', `Run All failed: ${errorMessage}`);
        runAllMessage.value = `Run All failed: ${errorMessage}`;
    } finally {
        isRunAllActive.value = false;
        currentlyPlaying.value = null;
    }
}

async function stopRunAll() {
    if (!isRunAllActive.value) return;
    runAllMessage.value = 'Stopping Run All...';
    addLog('warning', 'Run All stop requested.');
    try {
        await invoke('cancel_run_all');
    } catch (error) {
        const errorMessage = error instanceof Error ? error.message : String(error);
        addLog('error', `Failed to cancel Run All: ${errorMessage}`);
    }
}

let unlistenRunAllProgress: UnlistenFn | null = null;

onMounted(async () => {
    unlistenRunAllProgress = await listen<RunAllProgress>('run_all_progress', (event) => {
        handleRunAllProgress(event.payload);
    });
});

onUnmounted(() => {
    unlistenRunAllProgress?.();
    unlistenRunAllProgress = null;
});

provide<GameActionsProvider>(GameActionsKey, {
    canPlayGame,
    isGameInstalled,
    isExecutableRunning,
    isGameExecutableInstalled,
});
</script>

<template>
    <div class="container mx-auto px-4 py-8">
        <!-- Center dialog -->
        <dialog id="dialog" class="dialogStyle inset-0 bg-neutral-800 bg-opacity-50
        border border-neutral-300 dark:border-neutral-600 rounded-lg
        transition-opacity duration-300 ease-in-out z-50
        "
        style="left: 50%; top: 50%; transform: translate(-50%, -50%)"
        ref="dialogRef">
            <div class="flex flex-col items-center justify-center p-6" >
                <div class="mb-4 text-neutral-500 dark:text-neutral-400">
                    <div v-if="dialogKey === 'rpc_message_1'">
                        <p>
                        This is only a feature in development.  
                        </p>
                        <p class="my-2">
                            It works but due to the nature that it tricks Discord into thinking you are playing a game
                            by sending an RPC using actual game ID rather than letting Discord detect you have a game/application running. 
                        </p>
                        <p>
                        This may flag your account as suspicious for self-botting.
                        </p>
                    </div>

                    <div v-if="dialogKey === 'no_game_selected'">
                        <p>
                            No game selected. Please select a game from the list on the left.
                        </p>
                    </div>
                </div>
                <div class="gap-2 flex">
                    <button
                    
                    class="
                text-neutral-500 dark:text-neutral-400 hover:text-neutral-700 dark:hover:text-neutral-300 
                border border-neutral-300 dark:border-neutral-600 rounded-lg px-4 py-1"
                @click="hideDialog()">
                    <span  v-if="dialogKey == 'rpc_message_1'">
                        Cancel 
                    </span>
                    <span v-else>OK</span>
                </button>
                
                <button 
                v-if="dialogKey === 'rpc_message_1'"
                class="text-neutral-500 dark:text-neutral-400 hover:text-neutral-700 dark:hover:text-neutral-300 
                border border-neutral-300 dark:border-neutral-600 rounded-lg px-4 py-1"
                @click="continueRPCRisk(selectedGame)">
                    Accept risk and continue
                </button>
                </div>
            </div>
        </dialog>
        <h1 class="text-3xl font-bold text-neutral-900 dark:text-white mb-6 text-center">
            Discord Quest Badge Completer
        </h1>

        <!-- Run All Games -->
        <div class="mb-6 bg-white dark:bg-neutral-900 p-4 rounded-xl border border-neutral-200 dark:border-neutral-800 shadow-sm">
            <div class="flex flex-col md:flex-row md:items-center md:justify-between gap-3">
                <div>
                    <h2 class="text-lg font-semibold text-neutral-900 dark:text-white">Run All Games</h2>
                    <p class="text-sm text-neutral-500 dark:text-neutral-400">
                        Opens every game in the list one by one in order, waits for the delay, closes it, then continues with the next game.
                    </p>
                    <p class="text-xs text-neutral-500 dark:text-neutral-400 mt-2">
                        Note: Discord must detect and register every game, and the badge is not awarded immediately. After the run finishes, it can take Discord 1-2 days to award the badge.
                    </p>
                </div>
                <div class="flex flex-wrap items-center gap-2">
                    <label for="run-all-delay" class="text-sm text-neutral-600 dark:text-neutral-300 whitespace-nowrap">
                        Wait per game (s)
                    </label>
                    <input id="run-all-delay" v-model.number="runAllDelaySec" type="number" min="0" step="1"
                        :disabled="isRunAllActive"
                        class="w-20 px-2 py-1 border border-neutral-300 dark:border-neutral-700 rounded-md bg-white dark:bg-neutral-800 text-neutral-800 dark:text-white focus:outline-none focus:ring-2 focus:ring-green-500 focus:border-green-500 disabled:opacity-50" />
                    <button v-if="!isRunAllActive" @click="startRunAll" :disabled="gameList.length === 0"
                        class="px-4 py-2 rounded-lg bg-green-600 hover:bg-green-500 disabled:bg-green-800 disabled:text-neutral-300 disabled:cursor-not-allowed text-white font-medium shadow-sm transition-colors">
                        Run All ({{ gameList.length }})
                    </button>
                    <button v-else @click="stopRunAll"
                        class="px-4 py-2 rounded-lg bg-red-600 hover:bg-red-500 text-white font-medium shadow-sm transition-colors">
                        Stop
                    </button>
                </div>
            </div>
            <div v-if="isRunAllActive || runAllMessage" class="mt-3">
                <div class="w-full bg-neutral-200 dark:bg-neutral-800 rounded-full h-2 overflow-hidden">
                    <div class="bg-green-500 h-2 transition-all duration-300"
                        :style="{ width: runAllProgressPercent + '%' }"></div>
                </div>
                <div class="mt-1 text-sm text-neutral-600 dark:text-neutral-400 flex flex-wrap justify-between gap-2">
                    <span>{{ runAllMessage }}</span>
                    <span>
                        {{ runAllCompleted }} / {{ runAllTotal }} completed<span v-if="runAllErrors > 0">, {{ runAllErrors }} failed</span>
                    </span>
                </div>
            </div>
        </div>

        <!-- refetch game list fetch status. will appear on top left -->
        <Transition 
            enter-active-class="transition-opacity duration-300 delay-100 ease-in-out"
            leave-active-class="transition-opacity duration-600 delay-100 ease-in-out"  
            enter-from-class="opacity-0 translate-y-2 ease-in-out"
            enter-to-class="opacity-100 translate-y-0 ease-in-out"
        >
            <div class="absolute top-20 left-4 z-20 " v-if="shouldShowNotificationContainer && !allFetchDone">
                <!-- Fetching from mirror loading indicator --> 
                <Transition 
                    enter-active-class="transition-opacity duration-300 delay-100 ease-in-out"
                    leave-active-class="transition-opacity duration-600 delay-100 ease-in-out"  
                    enter-from-class="opacity-0 translate-y-2 ease-in-out"
                    enter-to-class="opacity-100 translate-y-0 ease-in-out"
                >
                    <div v-if="isLoadingGH" class="text-sm text-neutral-500 dark:text-neutral-400">
                        Fetching game list from GitHub mirror... 
                      <div class="border-full h-2 w-2 bg-green-500 rounded-full inline-block ml-2 animate-pulse"></div>
                    </div>
                </Transition>
                <TimedNotification
                    :is-ready="isReadyGH" 
                    :duration="1500"
                    container-class="text-sm text-neutral-500 dark:text-neutral-400"
                > 
                    Game list from mirror fetched <span class="text-green-400">✓</span>
                </TimedNotification>

                <!-- Fetching from Discord loading indicator -->
                <Transition 
                    enter-active-class="transition-opacity duration-300 delay-100 ease-in-out"
                    leave-active-class="transition-opacity duration-600 delay-100 ease-in-out"  
                    enter-from-class="opacity-0 translate-y-2 ease-in-out"
                    enter-to-class="opacity-100 translate-y-0 ease-in-out"
                >
                    <div v-if="isLoadingDiscord" class="text-sm text-neutral-500 dark:text-neutral-400">
                        Fetching game list directly from Discord...
                        <div class="border-full h-2 w-2 bg-green-500 rounded-full inline-block ml-2 animate-pulse"></div>
                    </div>
                </Transition>
                <TimedNotification
                    :is-ready="isReadyDiscord" 
                    :duration="1500"
                    container-class="text-sm text-neutral-500 dark:text-neutral-400"
                > 
                    Game list from Discord fetched <span class="text-green-400">✓</span>
                </TimedNotification>

                
                <!-- Fetching from bundled loading indicator -->
                <Transition 
                    enter-active-class="transition-opacity duration-300 delay-100 ease-in-out"
                    leave-active-class="transition-opacity duration-600 delay-100 ease-in-out"  
                    enter-from-class="opacity-0 translate-y-2 ease-in-out"
                    enter-to-class="opacity-100 translate-y-0 ease-in-out"
                >
                    <div v-if="isLoadingBundled" class="text-sm text-neutral-500 dark:text-neutral-400">
                        Fetching game list from bundled game list...
                        <div class="border-full h-2 w-2 bg-green-500 rounded-full inline-block ml-2 animate-pulse"></div>
                    </div>
                </Transition>
                <TimedNotification
                    :is-ready="isReadyBundled" 
                    :duration="1500"
                    container-class="text-sm text-neutral-500 dark:text-neutral-400"
                > 
                    Game list from bundle pre-loaded <span class="text-green-400">✓</span>
                </TimedNotification>

            </div>
        </Transition>

        <!-- Search Bar -->
        <div class="mb-8">
            <div class="relative" ref="searchResultContainerRef">
               <div>
                 <input v-model="searchQuery" type="text" placeholder="Search Discord Verified games..."
                    class="w-full px-4 py-2 border border-neutral-300 dark:border-neutral-700 rounded-lg bg-white dark:bg-neutral-900 text-neutral-800 dark:text-white placeholder-neutral-400 dark:placeholder-neutral-500 focus:outline-none focus:ring-2 focus:ring-green-500 focus:border-green-500"
                    @focus="openSearchResults" @blur="handleSearchBlur" />

                <!-- buttons to refetch game list -->
                <button
                    @click="fetchGameList()"
                    class="absolute right-0 top-1/2 transform -translate-y-1/2 px-3 mr-2 py-1 text-sm bg-neutral-200 dark:bg-neutral-800 hover:bg-neutral-300 dark:hover:bg-neutral-700 text-neutral-700 dark:text-neutral-200 border border-neutral-300 dark:border-neutral-700 rounded-md">
                    <span class="wrap whitespace-nowrap text-xs">
                        Refetch Game List
                    </span>
                </button>   
               </div>
                <div v-if="searchResultsIsOpen" @click="isOnSearchResults = true"
                    class="absolute z-50 mt-1 w-full bg-white dark:bg-neutral-900 border border-neutral-300 dark:border-neutral-700 rounded-lg shadow-lg max-h-60 overflow-y-auto">
                    <div v-if="searchResults.length > 0">
                        <div v-for="game in searchResults" :key="game.item.id"
                            class="p-3 hover:bg-neutral-100 dark:hover:bg-neutral-800 border-b border-neutral-200 dark:border-neutral-800 last:border-b-0">
                            <div class="flex justify-between items-center">
                                <div>
                                    <div class="font-medium text-neutral-800 dark:text-white">
                                        {{ game.item.name }}
                                    </div>
                                    <div class="text-sm text-neutral-500 dark:text-neutral-400">ID: {{ game.item.id }}</div>
                                    <div class="text-xs text-neutral-500 dark:text-neutral-400">
                                        Executables:
                                        <ul class="list-disc list-inside">
                                            <li v-for="exe in game.item.executables" :key="exe.name"
                                                class="text-neutral-500 dark:text-neutral-400">
                                                <span class="font-mono">
                                                {{ exe.name }}
                                                ({{ exe.os }})</span>
                                            </li>
                                        </ul>
                                    </div>
                                </div>
                                <button @click="addGameToList(game.item)"
                                    class="ml-2 px-3 py-1 text-sm bg-green-600 hover:bg-green-500 text-white rounded-md">
                                    Add game to list
                                </button>
                            </div>
                        </div>
                    </div>
                    <!-- Some help -->
                    <div v-if="searchResults.length === 0"
                        class="p-3 hover:bg-neutral-100 dark:hover:bg-neutral-800 border-b border-neutral-200 dark:border-neutral-800 last:border-b-0 text-neutral-500 dark:text-neutral-400">
                        Search for games by name. <br>
                        Click "Add game to list" to add them to your selected games.
                    </div>
                </div>
            </div>
        </div>

        <!-- Two-Column Layout with right fixed column -->
        <div class="grid grid-cols-1 md:grid-cols-2 gap-6 relative">
            <!-- Left Column: Selected Games (scrollable) -->
            <!--  max-h-[70vh] overflow-y-auto : add these somewhere to just scroll the content  -->
            <div class="bg-white dark:bg-neutral-900 p-4 rounded-xl border border-neutral-200 dark:border-neutral-800 shadow-sm">
                <h2
                    class="text-xl font-bold text-neutral-900 dark:text-white mb-4 sticky top-0 bg-white dark:bg-neutral-900 py-2 z-10">
                    Games ({{ gameList.length }})</h2>
                <div v-if="gameList.length === 0" class="text-neutral-500 dark:text-neutral-400 text-center py-8">
                    No games selected. Search and add games from the search bar.
                </div>
                <div v-else class="space-y-4">
                    <div v-for="game in gameList" :key="game.id" 
                        class="p-3 border border-neutral-200 dark:border-neutral-800 rounded-lg
                        hover:bg-neutral-100 dark:hover:bg-neutral-800/60 transition-colors 
                        duration-200 ease-in-out" 
                        :class="[
                            {
                                'ring-1 ring-neutral-400 dark:ring-neutral-500 bg-neutral-100 dark:bg-neutral-800/70': selectedGame?.uid === game.uid,
                            }
                        ]" @click="selectGame(game)"
                    >
                        <div class="flex justify-between items-center">
                            <div class="flex items-center gap-1">
                                <div class="font-medium text-neutral-800 dark:text-white">{{ game.name }}</div>
                                <div class="relative inline-flex items-center">
                                    <div class="w-2 h-2 bg-white absolute rounded-full" style="left: 50%; top: 50%; transform: translate(-50%, -50%)"></div>
                                    <div class="relative inline-block">
                                     <IconVerified class="w-5 h-5 text-indigo-500 dark:text-indigo-400"></IconVerified>
                                    </div>
                                </div>
                            </div>
                            <button @click="removeGameFromList(game)" class="text-red-300 hover:text-red-400"
                                v-if="!game.is_running && !isRunAllActive"> 
                                Remove
                            </button>
                        </div>
                        <div class="flex space-x-2 mt-2">
                            <!-- Previously play button was here -->
                            <div class="text-sm text-green-500 dark:text-green-400" v-if="game.is_running">
                                Running
                            </div>
                        </div>
                    </div>
                </div>
            </div>

            <!-- Right Column: Game Actions (fixed position) -->
            <div class="bg-white dark:bg-neutral-900 p-4 rounded-xl border border-neutral-200 dark:border-neutral-800 shadow-sm md:sticky md:top-4 self-start" :key="forceRerenderKey">
                <h2 class="text-xl font-bold text-neutral-900 dark:text-white mb-4">Game Actions</h2>
                <div class="space-y-4">
                    <div class="text-neutral-500 dark:text-neutral-400 mb-2 text-sm" v-if="!selectedGame || selectedGame === null">
                        Select a game from the left to perform actions.
                    </div>
                    
                    <div v-if="selectedGame" class="text-neutral-500 dark:text-neutral-400 mb-4 text-sm">
                        <strong>Name:</strong> {{ selectedGame.name }}<br>
                        <strong>ID:</strong> {{ selectedGame.id }}<br>
                        <strong v-if="selectedGame.aliases && selectedGame.aliases.length > 0">Aliases:</strong>
                        <ul v-if="selectedGame.aliases && selectedGame.aliases.length > 0" class="list-disc list-inside" >
                            <li v-for="alias in selectedGame.aliases" :key="alias"
                                class="text-neutral-500 dark:text-neutral-400">
                                <span class="font-mono">{{ alias }}</span>
                            </li>
                        </ul>
                    </div>
                    <button @click="handleTestRPC(selectedGame)"
                        class="w-full py-2 rounded-lg bg-neutral-200 hover:bg-neutral-300 dark:bg-neutral-800 dark:hover:bg-neutral-700 text-neutral-800 dark:text-neutral-100 border border-neutral-300 dark:border-neutral-700 transition-colors">
                        {{ isConnecting || isConnectedToRPC ? 'Disconnect to Discord Gateway' : 'Test RPC' }}
                    </button>

                    <!-- <button :disabled="!canCreateDummyGame(selectedGame)" @click="createDummyGame(selectedGame)" class="w-full py-2 rounded-lg"
                        :class="[
                            canCreateDummyGame(selectedGame)
                                ? 'bg-indigo-600 hover:bg-indigo-700 text-white'
                                : 'bg-indigo-400 cursor-not-allowed text-neutral-200'
                        ]">
                        Create Dummy Game
                    </button> -->

                    <!-- divider -->
                    <div class="border-t border-neutral-200 dark:border-neutral-800 my-4"></div>

                    <GameExecutables v-if="selectedGame" :game="selectedGame" 
                        @play="playGame"
                        @stop="stopPlaying"
                        @install_and_play="installAndPlay"
                    />

                    <!-- <button @click="playGame(selectedGame)" :disabled="!canPlayGame(selectedGame)"
                        class="w-full py-2 rounded-lg" :class="[
                            !canPlayGame(selectedGame)
                                ? 'bg-green-400 cursor-not-allowed text-neutral-100'
                                : 'bg-green-600 hover:bg-green-600 text-white'
                        ]">
                        {{ currentlyPlaying === selectedGame?.id ? 'Playing...' : 'Play' }}
                    </button>

                    <button @click="stopPlaying(selectedGame)" :disabled="!selectedGame?.is_running" :class="[
                        'w-full py-2 rounded-lg',
                        !selectedGame?.is_running
                            ? 'bg-neutral-400 cursor-not-allowed text-neutral-200'
                            : 'bg-red-600 hover:bg-red-700 text-white'
                    ]">
                        Stop Playing
                    </button> -->
                </div>

                <!-- Divider -->
                <div class="border-t border-neutral-200 dark:border-neutral-800 my-5"></div>

                <div class="mt-6 p-4 border border-neutral-200 dark:border-neutral-800 rounded-lg">
                    <h3 class="font-medium text-neutral-800 dark:text-neutral-100 mb-2">Status</h3>
                    <div class="text-sm text-neutral-500 dark:text-neutral-400 mb-2">
                        Check Discord to see if it displays that you are playing a game.
                    </div>
                    <div v-if="currentlyPlaying" class="text-neutral-500 dark:text-neutral-400">
                        Currently playing: <span class="text-green-600"> {{gameList.find(g => g.id ===
                            currentlyPlaying)?.name }}</span>
                    </div>
                    <div v-else class="text-neutral-500 dark:text-neutral-400">
                        Not playing any game
                    </div>
                </div>

                <div v-if="selectedGame" class="my-4">
                    <h3 class="font-medium text-neutral-800 dark:text-neutral-100 mb-2">Game Info</h3>
                    <!-- Game info -->
                    <!-- <div class="text-sm text-neutral-500 dark:text-neutral-400 mb-2">
                    
                        <strong>Aliases:</strong>
                        <ul class="list-disc list-inside">
                            <li v-for="alias in selectedGame.aliases" :key="alias"
                                class="text-neutral-500 dark:text-neutral-400">
                                <span class="font-mono">{{ alias }}</span>
                            </li>
                        </ul>
                        <strong>Executables:</strong>
                        <ul class="list-disc list-inside">
                            <li v-for="exe in getExecutables(selectedGame)" :key="exe"
                                class="text-neutral-500 dark:text-neutral-400">
                                <span class="font-mono">{{ exe }}</span>
                            </li>
                        </ul>
                    </div> -->
                </div>
            </div>
        </div>
    </div>
</template>

<style scoped>
@reference "../theme/style.css";

.dialogStyle::backdrop {
    @apply bg-black/70 backdrop-blur-xs;
}
</style>