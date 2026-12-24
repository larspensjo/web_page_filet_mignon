import "@testing-library/jest-dom/vitest";

if (
	typeof HTMLDialogElement !== "undefined" &&
	!HTMLDialogElement.prototype.showModal
) {
	HTMLDialogElement.prototype.showModal = function () {
		if (this.open)
			throw new DOMException("Dialog is already open", "InvalidStateError");
		this.open = true;
	};
	HTMLDialogElement.prototype.close = function () {
		if (!this.open) return;
		this.open = false;
		this.dispatchEvent(new Event("close"));
	};
}
