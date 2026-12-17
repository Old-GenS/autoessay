import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import { ScoreMarks } from "./ScoreMarks";

describe("ScoreMarks", () => {
  it("marks a score below its pass line in red", () => {
    render(
      <ScoreMarks
        scores={{ accuracy: 9.1, coherence: 7.2, style: 8.8, source_integrity: 9.0 }}
        thresholds={{ accuracy: 8.5, coherence: 8.5, style: 8.5, source_integrity: null }}
      />,
    );
    expect(screen.getByText("7.2")).toHaveClass("text-mark");
    expect(screen.getByText("9.1")).not.toHaveClass("text-mark");
    // A score the style doesn't use isn't shown as a number.
    expect(screen.getByText("n/a")).toBeInTheDocument();
    expect(screen.getByRole("meter", { name: "Coherence" })).toHaveAttribute("aria-valuenow", "7.2");
  });

  it("shows dashes before anything is scored", () => {
    render(<ScoreMarks scores={null} />);
    expect(screen.getAllByText("–")).toHaveLength(4);
  });
});
