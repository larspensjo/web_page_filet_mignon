import type { BodyResponse, SnapshotEnvelope, UiCommand } from "../ipc/types";

type Intent = { type: string; payload?: unknown };
type Receiver = (payload: unknown) => void;
const snapshotEvent = "harvester://snapshot";
function markdown(link: string | undefined) {
	return `The local report describes an event and its impact.

## Key Points

- The report identifies the organizations involved.
- Further details are in the [original report](${link ?? "https://review.invalid/unavailable"}).
- The [supporting report](https://review.invalid/unavailable) is unavailable.
- ![Map of the affected area](https://review.invalid/map.png)
`;
}

function createBridge(initial: SnapshotEnvelope) {
	const listeners = new Map<string, Set<Receiver>>();
	const intents: Intent[] = [];
	let fixture = initial;
	let served: SnapshotEnvelope | undefined;
	let generation = 0;

	function stamp(): SnapshotEnvelope {
		served = { ...fixture, generation: ++generation };
		return served;
	}

	function emit(event: string, payload: unknown) {
		for (const receive of listeners.get(event) ?? []) receive(payload);
	}

	return {
		intents,
		receive(event: string, receive: Receiver) {
			const subscribers = listeners.get(event) ?? new Set<Receiver>();
			listeners.set(event, subscribers);
			subscribers.add(receive);
			return () => {
				subscribers.delete(receive);
			};
		},
		emitSnapshot(next: SnapshotEnvelope) {
			fixture = next;
			const envelope = stamp();
			emit(snapshotEvent, envelope);
			return envelope.generation;
		},
		emitCommand(command: UiCommand) {
			emit("harvester://ui-command", command);
		},
		async answer(command: string, args?: { key?: string; payload?: Intent }) {
			switch (command) {
				case "get_snapshot":
					return stamp();
				case "fetch_body": {
					const reference = served?.view.right_pane.summary_markdown;
					if (!reference || reference.key !== args?.key) return null;
					const body: BodyResponse = {
						content_hash: reference.content_hash,
						text: markdown(
							served?.view.desktop_job_list.selected_job?.links[0]?.url,
						),
					};
					return body;
				}
				case "dispatch_intent": {
					const intent = args?.payload;
					if (!intent) throw new Error("Missing UI intent");
					intents.push(intent);
					return undefined;
				}
				default:
					throw new Error(`Unexpected render command: ${command}`);
			}
		},
	};
}

let bridge: ReturnType<typeof createBridge>;

export function installBridge(initial: SnapshotEnvelope) {
	bridge = createBridge(initial);
	return bridge;
}

export async function invoke<T>(
	command: string,
	args?: Parameters<typeof bridge.answer>[1],
): Promise<T> {
	return (await bridge.answer(command, args)) as T;
}

export async function listen<T>(
	event: string,
	callback: (event: { payload: T }) => void,
) {
	return bridge.receive(event, (payload) =>
		callback({ payload: payload as T }),
	);
}
