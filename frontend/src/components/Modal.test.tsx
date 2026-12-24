import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Modal } from "./Modal";

afterEach(cleanup);

// The caller leaves the dialog mounted, so only Modal's own guards apply.
function renderModal() {
	const onClose = vi.fn();
	render(
		<Modal
			title="Test"
			titleId="test-title"
			onClose={onClose}
			opener={() => null}
			fallbackFocus={() => {}}
		>
			{() => <button type="button">First</button>}
		</Modal>,
	);
	return { onClose, dialog: screen.getByRole<HTMLDialogElement>("dialog") };
}

const cancel = () => new Event("cancel", { cancelable: true });

it("reports a repeated cancel once", () => {
	const { onClose, dialog } = renderModal();
	fireEvent(dialog, cancel());
	fireEvent(dialog, cancel());
	expect(onClose.mock.calls).toEqual([["cancel"]]);
});

it("ignores a queued close event while the dialog is open", () => {
	const { onClose, dialog } = renderModal();
	fireEvent(dialog, new Event("close"));
	expect(onClose).not.toHaveBeenCalled();
});
