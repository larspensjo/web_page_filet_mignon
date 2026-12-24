import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dispatchIntent } from "../ipc/intent";
import { AddUrlModal } from "./AddUrlModal";

vi.mock("../ipc/intent", () => ({ dispatchIntent: vi.fn() }));

const focus = { opener: () => null, fallbackFocus: () => {} };

const submitCalls = (text: string) => [
	[{ type: "SetUrlInput", payload: { text } }],
	[{ type: "SubmitUrls" }],
];

describe("AddUrlModal", () => {
	afterEach(() => {
		cleanup();
		vi.clearAllMocks();
	});

	it("submits pasted text immediately and clears the box", () => {
		render(
			<AddUrlModal lastPasteStats={null} focus={focus} onClose={vi.fn()} />,
		);
		const box = screen.getByRole("textbox", { name: "URLs to add" });
		fireEvent.paste(box, {
			clipboardData: {
				getData: () => "https://a.invalid\nhttps://b.invalid",
			},
		});
		expect(vi.mocked(dispatchIntent).mock.calls).toEqual(
			submitCalls("https://a.invalid\nhttps://b.invalid"),
		);
		expect(box).toHaveValue("");
		expect(box).toHaveFocus();
		expect(screen.getByRole("dialog")).toHaveAttribute("open");
	});

	it("submits typed text on Add and on Ctrl+Enter", () => {
		render(
			<AddUrlModal lastPasteStats={null} focus={focus} onClose={vi.fn()} />,
		);
		const box = screen.getByRole("textbox", { name: "URLs to add" });
		const add = screen.getByRole("button", { name: "Add" });
		expect(add).toBeDisabled();
		fireEvent.change(box, { target: { value: "https://typed.invalid" } });
		add.focus();
		fireEvent.click(add);
		expect(add).toBeDisabled();
		expect(box).toHaveFocus();
		expect(vi.mocked(dispatchIntent).mock.calls).toEqual(
			submitCalls("https://typed.invalid"),
		);
		fireEvent.change(box, { target: { value: "https://keyed.invalid" } });
		fireEvent.keyDown(box, { key: "Enter", ctrlKey: true });
		expect(vi.mocked(dispatchIntent).mock.calls.slice(2)).toEqual(
			submitCalls("https://keyed.invalid"),
		);
		expect(box).toHaveFocus();
		expect(screen.getByRole("dialog")).toHaveAttribute("open");
	});

	it("ignores blank submissions", () => {
		render(
			<AddUrlModal lastPasteStats={null} focus={focus} onClose={vi.fn()} />,
		);
		const box = screen.getByRole("textbox", { name: "URLs to add" });
		fireEvent.paste(box, { clipboardData: { getData: () => "  \n" } });
		fireEvent.change(box, { target: { value: "   " } });
		fireEvent.keyDown(box, { key: "Enter", ctrlKey: true });
		expect(dispatchIntent).not.toHaveBeenCalled();
	});

	it("shows core's paste statistics only after a submission here", () => {
		const { rerender } = render(
			<AddUrlModal
				lastPasteStats={{ enqueued: 9, skipped: 9 }}
				focus={focus}
				onClose={vi.fn()}
			/>,
		);
		expect(screen.queryByRole("status")).not.toBeInTheDocument();
		fireEvent.paste(screen.getByRole("textbox", { name: "URLs to add" }), {
			clipboardData: { getData: () => "https://a.invalid" },
		});
		rerender(
			<AddUrlModal
				lastPasteStats={{ enqueued: 1, skipped: 0 }}
				focus={focus}
				onClose={vi.fn()}
			/>,
		);
		expect(screen.getByRole("status")).toHaveTextContent(
			"Queued 1, skipped 0.",
		);
	});

	it("closes on the Close button and on Escape", () => {
		const onClose = vi.fn();
		render(
			<AddUrlModal lastPasteStats={null} focus={focus} onClose={onClose} />,
		);
		fireEvent.click(screen.getByRole("button", { name: "Close" }));
		expect(onClose).toHaveBeenCalledTimes(1);
		cleanup();
		render(
			<AddUrlModal lastPasteStats={null} focus={focus} onClose={onClose} />,
		);
		const cancel = new Event("cancel", { cancelable: true });
		fireEvent(screen.getByRole("dialog"), cancel);
		expect(cancel.defaultPrevented).toBe(true);
		expect(onClose).toHaveBeenCalledTimes(2);
	});

	it("wraps Tab in both directions and skips the disabled Add button", () => {
		render(
			<AddUrlModal lastPasteStats={null} focus={focus} onClose={vi.fn()} />,
		);
		const box = screen.getByRole("textbox");
		const close = screen.getByRole("button", { name: "Close" });
		expect(box).toHaveFocus();
		expect(screen.getByRole("button", { name: "Add" })).toBeDisabled();
		expect(fireEvent.keyDown(box, { key: "Tab", shiftKey: true })).toBe(false);
		expect(close).toHaveFocus();
		expect(fireEvent.keyDown(close, { key: "Tab" })).toBe(false);
		expect(box).toHaveFocus();
		fireEvent.change(box, { target: { value: "https://typed.invalid" } });
		fireEvent.keyDown(box, { key: "Tab", shiftKey: true });
		expect(screen.getByRole("button", { name: "Add" })).toHaveFocus();
	});

	it("keeps the dialog open and focused during Strict Mode effect replay", async () => {
		const onClose = vi.fn();
		const fallbackFocus = vi.fn();
		render(
			<StrictMode>
				<AddUrlModal
					lastPasteStats={null}
					focus={{ ...focus, fallbackFocus }}
					onClose={onClose}
				/>
			</StrictMode>,
		);
		await Promise.resolve();
		expect(screen.getByRole("dialog")).toHaveAttribute("open");
		expect(screen.getByRole("textbox")).toHaveFocus();
		expect(fallbackFocus).not.toHaveBeenCalled();
		expect(onClose).not.toHaveBeenCalled();
	});
});
