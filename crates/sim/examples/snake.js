const N = 24, M = 18, S = 20;
let state = {best: 0, games: 0};
let every = 120, snake, dir, food, score, over;
function place() { do { food = {x: Math.floor(Math.random() * N), y: Math.floor(Math.random() * M)} } while (snake.some(p => p.x === food.x && p.y === food.y)) }
function start() { snake = [{x: 8, y: 9}, {x: 7, y: 9}, {x: 6, y: 9}]; dir = {x: 1, y: 0}; score = 0; over = false; state.games++; place() }
start();
function tick() {
  const head = {x: (snake[0].x + dir.x + N) % N, y: (snake[0].y + dir.y + M) % M};
  if (snake.some(p => p.x === head.x && p.y === head.y)) { state.best = Math.max(state.best, score); start(); return }
  snake.unshift(head);
  if (head.x === food.x && head.y === food.y) { score++; place() } else snake.pop();
}
function key(k) {
  const to = {ArrowUp: {x: 0, y: -1}, ArrowDown: {x: 0, y: 1}, ArrowLeft: {x: -1, y: 0}, ArrowRight: {x: 1, y: 0}}[k];
  if (to && to.x + dir.x !== 0) dir = to;
}
function view() {
  return [
    {type: "heading", text: "Snake"},
    {type: "text", text: `Score ${score}, best ${state.best}`},
    {type: "canvas", width: N * S, height: M * S, background: "surface", shapes: [
      ...snake.map(p => ({rect: [p.x * S, p.y * S, S - 2, S - 2], color: "good", radius: 4})),
      {circle: [food.x * S + 10, food.y * S + 10, 8], color: "bad"}
    ]}
  ];
}
