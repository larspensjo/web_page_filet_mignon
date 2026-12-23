const states = ["Normal", "Hover", "Keyboard focus", "Disabled"] as const;

export function RunButtonComparison() {
	return (
		<main>
			<section className="run-surface" aria-labelledby="comparison-title">
				<h1 id="comparison-title">Run button comparison</h1>
				<div className="run-comparison">
					{["a", "b"].map((palette) => (
						<section key={palette} data-run-palette={palette}>
							<h2>Option {palette.toUpperCase()}</h2>
							{states.map((state) => (
								<div className="run-comparison-state" key={state}>
									<span>{state}</span>
									<button
										className="run-primary"
										type="button"
										data-state={state}
										disabled={state === "Disabled"}
									>
										Run
									</button>
								</div>
							))}
						</section>
					))}
				</div>
			</section>
		</main>
	);
}
