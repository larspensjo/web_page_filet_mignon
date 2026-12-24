import { type ReactNode, useLayoutEffect, useRef } from "react";

type CloseReason = "cancel" | "submit";
export type DialogDismiss = (reason: CloseReason) => void;

export type DialogFocus = {
	opener: () => HTMLElement | null;
	fallbackFocus: () => void;
};

type ModalProps = DialogFocus & {
	title: string;
	titleId: string;
	onClose: DialogDismiss;
	children: (dismiss: DialogDismiss) => ReactNode;
};

function focusableControls(dialog: HTMLDialogElement) {
	return Array.from(
		dialog.querySelectorAll<HTMLElement>(
			"input:not([type=hidden]), textarea, select, button, a[href], [tabindex]",
		),
	).filter(
		(control) =>
			control.tabIndex >= 0 &&
			!control.matches(":disabled") &&
			!control.closest("[hidden]"),
	);
}

export function Modal({
	title,
	titleId,
	onClose,
	opener,
	fallbackFocus,
	children,
}: ModalProps) {
	const dialog = useRef<HTMLDialogElement>(null);
	const closeReason = useRef<CloseReason | null>(null);
	const cleaningUp = useRef(false);

	const dismiss: DialogDismiss = (reason) => {
		if (cleaningUp.current || closeReason.current) return;
		closeReason.current = reason;
		onClose(reason);
	};

	useLayoutEffect(() => {
		const element = dialog.current;
		if (!element) return;
		cleaningUp.current = false;
		if (!element.open) {
			// Native close would otherwise restore whichever element happened to
			// have focus at showModal(), even after an Export.
			if (document.activeElement instanceof HTMLElement)
				document.activeElement.blur();
			element.showModal();
		}
		focusableControls(element)[0]?.focus();
		return () => {
			cleaningUp.current = true;
			if (element.open) element.close();
			queueMicrotask(() => {
				// Strict Mode replays effects without removing the dialog. A new
				// request can also replace it in the same commit.
				if (element.isConnected) return;
				const selector = "dialog.modal[open]";
				if (document.activeElement?.closest(selector)) return;
				const remaining = document.querySelector<HTMLDialogElement>(selector);
				if (remaining) {
					focusableControls(remaining)[0]?.focus();
					return;
				}
				if (closeReason.current !== "submit") {
					const target = opener();
					if (target?.isConnected && !target.matches(":disabled")) {
						target.focus({ preventScroll: true });
						if (document.activeElement === target) return;
					}
				}
				fallbackFocus();
			});
		};
	}, [opener, fallbackFocus]);

	// A live update can disable the focused control, such as Export. The browser
	// would then drop focus to the inert page.
	useLayoutEffect(() => {
		const active = document.activeElement;
		if (dialog.current?.contains(active) && active?.matches(":disabled"))
			focusableControls(dialog.current)[0]?.focus();
	});

	return (
		<dialog
			className="modal"
			aria-labelledby={titleId}
			ref={dialog}
			onCancel={(event) => {
				event.preventDefault();
				dismiss("cancel");
			}}
			onClose={(event) => {
				// A browser can close the dialog without a cancelable cancel event.
				// Ignore a queued close from cleanup if the dialog has reopened.
				if (!event.currentTarget.open) dismiss("cancel");
			}}
			onKeyDown={(event) => {
				if (event.key !== "Tab") return;
				const controls = focusableControls(event.currentTarget);
				const first = controls[0];
				const last = controls.at(-1);
				const active = document.activeElement;
				if (
					(event.shiftKey ? active === first : active === last) ||
					!controls.some((control) => control === active)
				) {
					event.preventDefault();
					(event.shiftKey ? last : first)?.focus();
				}
			}}
		>
			<h2 id={titleId} className="modal-title">
				{title}
			</h2>
			{children(dismiss)}
		</dialog>
	);
}
