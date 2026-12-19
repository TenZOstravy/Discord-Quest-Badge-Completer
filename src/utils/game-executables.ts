import type { GameExecutable } from '@/types/types';

const illegalChars = ['>', '<', ':', '"', '|', '?', '*'];

export function isValidExecutableName(name: string) {
    return !illegalChars.some(char => name.includes(char));
}

export function splitExecutableName(executable: GameExecutable) {
    const allSections = executable.name.split(/\\|\//);
    const last = allSections[allSections.length - 1];
    // remove file extension if there was none, just return the last section
    const name = last?.split('.').slice(0, -1).join('.') || last;
    return [...allSections.slice(0, -1), name];
}

export function getExecutablePath(executable: GameExecutable) {
    const allSections = executable.name.split(/\\|\//);
    return allSections.slice(0, -1).join('/');
}

export function getExecutableFilename(executable: GameExecutable) {
    const allSections = executable.name.split(/\\|\//);
    return allSections[allSections.length - 1] ?? executable.name;
}

export function toExecutablePayload(executable: GameExecutable): GameExecutable {
    return {
        ...executable,
        path: getExecutablePath(executable),
        segments: splitExecutableName(executable).length,
        filename: getExecutableFilename(executable),
    };
}
