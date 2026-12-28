# How it works

The app has two solvers. **Min-conflicts** takes one board and repairs it. The **genetic algorithm** breeds hundreds of boards and lets the better ones have more offspring. This page follows both on real runs that you can repeat with the same seed.

## The board

Both solvers store a board as one row number per column. This 8×8 board is `4 2 5 3 1 7 6 8`: the queen in column 1 is in row 4, the queen in column 2 is in row 2, and so on.

```text
1  . . . . Q . . .
2  . x . . . . . .
3  . . . x . . . .        Q  safe queen
4  Q . . . . . . .        x  attacked queen
5  . . Q . . . . .
6  . . . . . . x .
7  . . . . . x . .
8  . . . . . . . x
```

Each row number appears exactly once, so two queens can never share a row or a column. **Only diagonals can go wrong.** Solvers change a board by swapping the rows of two columns, which keeps that true.

A **conflict** is a pair of queens on the same diagonal, even with another queen between them. This board has three: columns 2 and 8, 4 and 7, and 6 and 7. But five queens are *attacked*, because column 7 is in two of the pairs. That is why the app's **Best conflicts** and its red attacked-queens badge show different numbers. A board is solved when both are zero.

## Min-conflicts

Min-conflicts works on a single board:

1. **Start greedily.** Place queens column by column, trying up to 16 random unused rows for one whose diagonals are still free. Most queens start out safe.
2. **Repair.** Visit every column. If its queen is attacked, try swapping rows with up to 32 random other columns, and keep the first swap that leaves fewer conflicts. One visit to every column is a **pass**.
3. **Restart if stuck.** If a pass changes nothing, build a new greedy board and carry on.

The board above is the starting board for size 8 and seed 138. It takes two passes, with one swap each:

```text
   start: 3 conflicts     pass 1: 1 conflict     pass 2: solved
1  . . . . Q . . .        . . . . Q . . .        . . . . Q . . .
2  . x . . . . . .        . . . . . . Q .        . . . . . . Q .
3  . . . x . . . .        . . . Q . . . .        . . . Q . . . .
4  Q . . . . . . .        Q . . . . . . .        Q . . . . . . .
5  . . Q . . . . .        . . x . . . . .        . . Q . . . . .
6  . . . . . . x .        . x . . . . . .        . . . . . . . Q
7  . . . . . x . .        . . . . . Q . .        . . . . . Q . .
8  . . . . . . . x        . . . . . . . Q        . Q . . . . . .
```

Pass 1 swaps columns 2 and 7. That clears all three conflicts but creates a new one, between columns 2 and 3. Pass 2 swaps columns 2 and 8, and the board is solved.

## The genetic algorithm

The genetic algorithm keeps a **population** of boards, 500 by default. They start out completely random. Each **epoch** makes new boards from the current ones, then cuts the population back to size. It has five steps, in this order: crossover, mutation, local search, survival and diversity. Epochs repeat until a board is solved or the epoch limit runs out.

**Crossover** adds 250 children, each combining two parents. A parent is chosen by a **tournament**: draw three boards at random and take the one with the fewest conflicts. **Roulette** selection instead gives every board a chance that grows steeply as its conflicts fall.

A child copies a run of columns from the first parent and takes the rest from the second. Plain copying could use a row twice, so a clashing row moves to a free column. This is called partially mapped crossover:

```text
parent 1   4 2 [5 3 1 7] 6 8      3 conflicts
parent 2   1 5  8 6 3 7  2 4      solved
child      6 8 [5 3 1 7] 2 4      2 conflicts
```

As here, a child can be worse than a parent. The method relies on making many of them.

**Mutation** swaps two random columns, for better or worse, in 16 % of the boards. **Local search**, if you turn it on, also tries random swaps but keeps only those that remove conflicts.

**Survival** keeps the 50 best boards, the **elites**, and removes others at random until 500 are left. Elites are also exempt from mutation, so the best board is never lost.

**Diversity** guards against a population of copies, which crossover cannot improve. If fewer than 50 distinct boards remain, new random boards replace the worst ones.

### When progress stalls

The longer the best count stays flat, the harder the algorithm shakes things up: the mutation rate climbs from 16 % toward 60 %, and the share of elites falls from 10 % toward 2.5 %. An improvement resets both.

After 250 flat epochs comes a **restart**: the best 5 boards stay and 495 new random ones join them. The wait is a twentieth of the epoch limit, but never less than 50 epochs or more than 500.

### A real run

This is the app's default run: 18×18, seed 42. These are the epochs where the best count improved:

| Epoch | Best conflicts | Average conflicts | Distinct boards |
|---:|---:|---:|---:|
| 0 | 5 | 11.7 | 100 % |
| 1 | 4 | 11.0 | 100 % |
| 4 | 3 | 9.6 | 97 % |
| 11 | 2 | 8.4 | 94 % |
| 23 | 1 | 7.3 | 89 % |
| 39 | 0 | 4.0 | 64 % |

The average falls as good boards spread, and diversity falls with it. That is the tradeoff behind most of the settings: push too hard for good boards and the population turns into copies; push too little and it wanders.

About 1 in 10 million random 18×18 arrangements is a solution. This run found one after breeding 9,750 children. An 8×8 board is too easy to show much: 1 in 438 arrangements is a solution, so 500 random boards usually include one before the first epoch.

### What each setting does

| Setting | Default | Raising it |
|---|---:|---|
| Population | 500 | Explores more per epoch, but each epoch takes longer |
| Tournament size | 3 | Favors good parents more strongly, so diversity falls faster |
| Offspring ratio | 50 % | Makes more children per epoch, and replaces more of the population |
| Mutation rate | 16 % | Adds variety, but breaks more good boards. Near 60 % there is no room left to climb when progress stalls |
| Elite ratio | 10 % | Protects more of the best boards, and leaves less room for new ones |
| Minimum diversity | 10 % | Steps in earlier with random boards |
| Local search rate | 0 % | Improves more boards directly, but adds work to every epoch |

The [benchmark report](https://github.com/andreashdez/n_queens_problem/blob/main/benchmarks/README.md#choosing-the-defaults) explains how the defaults were chosen.

## Why min-conflicts is so much faster

| Board | Genetic algorithm | Min-conflicts |
|---:|---:|---:|
| 18×18 | 5.4 ms | 0.007 ms |
| 100×100 | 49.9 ms | 0.021 ms |
| 1,000×1,000 | not measured | 0.16 ms |

These are median times over 20 seeds, from the [min-conflicts benchmark](https://github.com/andreashdez/n_queens_problem/blob/main/benchmarks/README.md#min-conflicts-baseline-2026-10-22). Three things add up:

- **It starts closer.** A greedy board has few conflicts; a random one has many.
- **It aims.** Every swap starts from an attacked queen, and it only keeps swaps that help. Crossover and mutation change boards blindly and leave the sorting out to selection.
- **Its steps are cheap.** It counts the queens on each diagonal, so judging a swap means checking a few counters, however large the board. The genetic algorithm looks at every queen to score a new board, and does that for hundreds of boards per epoch.

N-Queens also suits repair unusually well: a swap affects only a few diagonals, so fixing one conflict rarely disturbs the rest of a large board. Min-conflicts is here as a baseline that shows what the genetic algorithm is up against.

## Why a seed repeats a run

Every random choice in a run comes from one generator started from the seed, and the choices are always made in the same order. Where work is spread over several CPU cores, the random choices are made first. So the same seed and settings give the same boards on the desktop, in the browser and on the command line, though solver times differ. A new version of the solver can change them.

## Try it

These links open the app with the settings filled in.

- **Watch a repair.** [Open the 8×8 board](https://andreashdez.com/n_queens_problem/?solver=min-conflicts&size=8&seed=138) from this page, then press **Step** three times: the starting board, pass 1, pass 2. The line under the board names the columns each pass swapped, and yellow squares mark the move.
- **Watch the default run.** [Open 18×18 with seed 42](https://andreashdez.com/n_queens_problem/?size=18&seed=42) and press **Run**. The best count drops at the epochs in the table above. Or press **Step** to go one epoch at a time: the line under the board gives the best count, the average and the share of distinct boards.
- **Watch a restart.** [Open 100×100 with seed 11](https://andreashdez.com/n_queens_problem/?size=100&seed=11), choose **Max** speed and press **Run**. It gets stuck at one conflict, restarts at epoch 399, and solves the board at epoch 531. Press **T** to jump to the restart: the average leaps from 9.9 to 64.1 conflicts as random boards join.
- **Test a setting.** One run proves little. Run a [batch](user-guide.md#run-a-batch) of 50 seeds, change one setting, and compare the success rate and median epochs.
