import type { Meta, StoryObj } from "@storybook/react-vite";
import { Painting } from "./Painting";

const meta = {
  title: "Gallery/Painting",
  component: Painting,
  args: {
    theme: "ink",
    code: `for (let y = 0; y < 24; y++) {
  const gap = 8 + 7 * Math.cos(y / 4)
  const thread = " ".repeat(gap) + "╱"
  console.log(thread.repeat(5))
}`,
  },
  argTypes: {
    theme: { control: "select", options: ["ink", "paper", "forest"] },
  },
} satisfies Meta<typeof Painting>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Ink: Story = { name: "夜空" };
export const Paper: Story = { name: "和紙", args: { theme: "paper" } };
export const Forest: Story = { name: "深緑", args: { theme: "forest" } };
