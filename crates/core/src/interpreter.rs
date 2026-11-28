//! 脚本运行时：变量、表达式、if/elif/else、while/for/loop、break/continue。
//!
//! 与旧版 C# 行为保持一致：执行步数上限 200 万、while 迭代上限 20 万。

use crate::expression::{self, Expr};
use crate::model::{Action, ActionKind};
use crate::script::{validate, Value, Variables};
use std::collections::{HashMap, HashSet};

/// 叶子动作（点击/等待/按键/找图…）的执行结果。
pub enum LeafResult {
    Continue,
    Stop,
    SkipRound,
    /// 向脚本变量表写入（例如找图结果 found/found_x/found_y），随后继续。
    SetVariables(Vec<(String, Value)>),
}

/// 平台侧宿主：提供内置变量、内置函数与叶子动作执行。
pub trait ScriptHost {
    fn get_variable(&self, name: &str) -> Result<Value, String>;
    fn call_function(&self, name: &str, args: &[Value]) -> Result<Value, String>;
    fn execute_leaf(&mut self, action: &Action) -> Result<LeafResult, String>;
    fn report(&mut self, message: &str);
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Completed,
    Stopped,
    SkippedRound,
    Failed(String),
}

struct Program {
    next_branch: Vec<i32>,
    branch_skip: Vec<i32>,
    loop_end: Vec<i32>,
    end_kind: Vec<u8>, // 0=普通 1=while 2=loop 3=for 4=if
}

fn analyze(actions: &[Action]) -> Result<Program, String> {
    let n = actions.len();
    let mut program = Program {
        next_branch: vec![-1; n],
        branch_skip: vec![-1; n],
        loop_end: vec![-1; n],
        end_kind: vec![0; n],
    };
    let mut stack: Vec<(usize, ActionKind, Vec<usize>)> = Vec::new();

    for (i, action) in actions.iter().enumerate() {
        match action.kind {
            ActionKind::If | ActionKind::While | ActionKind::Loop | ActionKind::For => {
                stack.push((i, action.kind, Vec::new()));
            }
            ActionKind::ElseIf | ActionKind::Else => {
                match stack.last_mut() {
                    Some((_, ActionKind::If, branches)) => branches.push(i),
                    _ => return Err(format!("第 {} 个动作：分支没有对应的 if", i + 1)),
                }
            }
            ActionKind::EndBlock => {
                let (start, kind, branches) = stack.pop().ok_or_else(|| format!("第 {} 个动作：多余的 end", i + 1))?;
                program.loop_end[start] = i as i32;
                program.end_kind[i] = match kind {
                    ActionKind::While => 1,
                    ActionKind::Loop => 2,
                    ActionKind::For => 3,
                    _ => 4,
                };
                if kind == ActionKind::If {
                    for (b, branch) in branches.iter().enumerate() {
                        program.branch_skip[*branch] = (i + 1) as i32;
                        program.next_branch[*branch] =
                            branches.get(b + 1).map(|v| *v as i32).unwrap_or(i as i32);
                    }
                    program.next_branch[start] = branches.first().map(|v| *v as i32).unwrap_or(i as i32);
                }
            }
            _ => {}
        }
    }
    if let Some((_, kind, _)) = stack.last() {
        return Err(format!("有未闭合的块：{:?}", kind));
    }
    Ok(program)
}

enum LoopFrame {
    While { start: usize, end: usize, iterations: u64 },
    Loop { start: usize, end: usize, remaining: i64 },
    For { start: usize, end: usize, var: String, end_value: f64, step: f64 },
}

impl LoopFrame {
    fn end(&self) -> usize {
        match self {
            LoopFrame::While { end, .. } | LoopFrame::Loop { end, .. } | LoopFrame::For { end, .. } => *end,
        }
    }
}

struct Interpreter {
    program: Program,
    vars: Variables,
    cache: HashMap<String, Expr>,
}

impl Interpreter {
    fn eval<H: ScriptHost>(&mut self, text: &str, host: &H) -> Result<Value, String> {
        if !self.cache.contains_key(text) {
            let expr = expression::parse(text)?;
            self.cache.insert(text.to_string(), expr);
        }
        let expr = self.cache.get(text).expect("cached").clone();
        let vars = &self.vars;
        expression::eval(
            &expr,
            &|name| match vars.get(name) {
                Some(value) => Ok(value.clone()),
                None => host.get_variable(name),
            },
            &|name, args| host.call_function(name, args),
        )
    }

    fn eval_truthy<H: ScriptHost>(&mut self, text: &str, host: &H) -> Result<bool, String> {
        self.eval(text, host).map(|v| v.truthy())
    }
}

const MAX_STEPS: u64 = 2_000_000;
const MAX_WHILE_ITERATIONS: u64 = 200_000;
const MAX_LOOP_COUNT: f64 = 10_000_000.0;

/// 执行一段动作序列。
pub fn run<H: ScriptHost>(actions: &[Action], host: &mut H) -> Outcome {
    if let Err(error) = validate(actions) {
        host.report(&error);
        return Outcome::Failed(error);
    }
    let program = match analyze(actions) {
        Ok(program) => program,
        Err(error) => {
            host.report(&error);
            return Outcome::Failed(error);
        }
    };

    let mut interpreter = Interpreter {
        program,
        vars: Variables::default(),
        cache: HashMap::new(),
    };

    let mut pc: i64 = 0;
    let mut steps: u64 = 0;
    let mut loops: Vec<LoopFrame> = Vec::new();
    let mut eval_branch: HashSet<usize> = HashSet::new();

    macro_rules! fail {
        ($message:expr) => {{
            let message = $message;
            host.report(&message);
            return Outcome::Failed(message);
        }};
    }

    while pc >= 0 && (pc as usize) < actions.len() {
        steps += 1;
        if steps > MAX_STEPS {
            fail!("脚本执行步数超过上限，已停止（可能是死循环）".to_string());
        }
        let index = pc as usize;
        let action = &actions[index];

        match action.kind {
            ActionKind::SetVariable => {
                let value = match interpreter.eval(&action.expression, host) {
                    Ok(value) => value,
                    Err(error) => fail!(error),
                };
                if action.var_name.trim().is_empty() {
                    fail!("变量名为空".to_string());
                }
                interpreter.vars.set(&action.var_name, value);
                pc += 1;
            }

            ActionKind::Log => {
                let value = match interpreter.eval(&action.expression, host) {
                    Ok(value) => value,
                    Err(error) => fail!(error),
                };
                host.report(&value.as_text());
                pc += 1;
            }

            ActionKind::If => {
                let truthy = match interpreter.eval_truthy(&action.expression, host) {
                    Ok(truthy) => truthy,
                    Err(error) => fail!(error),
                };
                if truthy {
                    pc += 1;
                } else {
                    let target = interpreter.program.next_branch[index];
                    if target < 0 {
                        pc += 1;
                    } else {
                        eval_branch.insert(target as usize);
                        pc = target as i64;
                    }
                }
            }

            ActionKind::ElseIf => {
                if !eval_branch.remove(&index) {
                    pc = interpreter.program.branch_skip[index] as i64;
                } else {
                    let truthy = match interpreter.eval_truthy(&action.expression, host) {
                        Ok(truthy) => truthy,
                        Err(error) => fail!(error),
                    };
                    if truthy {
                        pc += 1;
                    } else {
                        let target = interpreter.program.next_branch[index];
                        if target < 0 {
                            pc += 1;
                        } else {
                            eval_branch.insert(target as usize);
                            pc = target as i64;
                        }
                    }
                }
            }

            ActionKind::Else => {
                if eval_branch.remove(&index) {
                    pc += 1;
                } else {
                    pc = interpreter.program.branch_skip[index] as i64;
                }
            }

            ActionKind::While => {
                let existing = matches!(loops.last(), Some(LoopFrame::While { start, .. }) if *start == index);
                if !existing {
                    loops.push(LoopFrame::While {
                        start: index,
                        end: interpreter.program.loop_end[index] as usize,
                        iterations: 0,
                    });
                }
                let truthy = match interpreter.eval_truthy(&action.expression, host) {
                    Ok(truthy) => truthy,
                    Err(error) => fail!(error),
                };
                if truthy {
                    if let Some(LoopFrame::While { iterations, .. }) = loops.last_mut() {
                        *iterations += 1;
                        if *iterations > MAX_WHILE_ITERATIONS {
                            fail!("while 循环次数超过上限，已停止（可能是死循环）".to_string());
                        }
                    }
                    pc += 1;
                } else {
                    loops.pop();
                    pc = interpreter.program.loop_end[index] as i64 + 1;
                }
            }

            ActionKind::Loop => {
                let existing = matches!(loops.last(), Some(LoopFrame::Loop { start, .. }) if *start == index);
                if !existing {
                    let total = match interpreter.eval(&action.expression, host) {
                        Ok(value) => value.as_number().round(),
                        Err(error) => fail!(error),
                    };
                    if total < 0.0 || total > MAX_LOOP_COUNT {
                        fail!("loop 次数无效（0 ~ 10000000）".to_string());
                    }
                    loops.push(LoopFrame::Loop {
                        start: index,
                        end: interpreter.program.loop_end[index] as usize,
                        remaining: total as i64,
                    });
                    if total < 1.0 {
                        loops.pop();
                        pc = interpreter.program.loop_end[index] as i64 + 1;
                        continue;
                    }
                } else if let Some(LoopFrame::Loop { remaining, .. }) = loops.last() {
                    if *remaining <= 0 {
                        loops.pop();
                        pc = interpreter.program.loop_end[index] as i64 + 1;
                        continue;
                    }
                }
                pc += 1;
            }

            ActionKind::For => {
                let existing = matches!(loops.last(), Some(LoopFrame::For { start, .. }) if *start == index);
                if !existing {
                    let start_value = match interpreter.eval(&action.param_a, host) {
                        Ok(value) => value.as_number(),
                        Err(error) => fail!(error),
                    };
                    let end_value = match interpreter.eval(&action.param_b, host) {
                        Ok(value) => value.as_number(),
                        Err(error) => fail!(error),
                    };
                    let mut step = if action.param_c.trim().is_empty() {
                        1.0
                    } else {
                        match interpreter.eval(&action.param_c, host) {
                            Ok(value) => value.as_number(),
                            Err(error) => fail!(error),
                        }
                    };
                    if step.abs() < 1e-12 {
                        step = 1.0;
                    }
                    if action.var_name.trim().is_empty() {
                        fail!("for 的变量名无效".to_string());
                    }
                    interpreter.vars.set(&action.var_name, Value::Number(start_value));
                    loops.push(LoopFrame::For {
                        start: index,
                        end: interpreter.program.loop_end[index] as usize,
                        var: action.var_name.clone(),
                        end_value,
                        step,
                    });
                }

                let current = interpreter.vars.get(&action.var_name).map(|v| v.as_number()).unwrap_or(0.0);
                let (for_end, for_step) = match loops.last() {
                    Some(LoopFrame::For { end_value, step, .. }) => (*end_value, *step),
                    _ => (0.0, 1.0),
                };
                let keeps_going = if for_step > 0.0 { current <= for_end + 1e-9 } else { current >= for_end - 1e-9 };
                if keeps_going {
                    pc += 1;
                } else {
                    loops.pop();
                    pc = interpreter.program.loop_end[index] as i64 + 1;
                }
            }

            ActionKind::Break => {
                if let Some(frame) = loops.pop() {
                    pc = frame.end() as i64 + 1;
                } else {
                    pc += 1;
                }
            }

            ActionKind::Continue => {
                pc = match loops.last() {
                    Some(LoopFrame::While { start, .. }) => *start as i64,
                    Some(frame) => frame.end() as i64,
                    None => pc + 1,
                };
            }

            ActionKind::EndBlock => {
                match interpreter.program.end_kind[index] {
                    1 => {
                        pc = match loops.last() {
                            Some(LoopFrame::While { start, .. }) => *start as i64,
                            _ => pc + 1,
                        };
                    }
                    2 => {
                        let (start, end) = match loops.last() {
                            Some(LoopFrame::Loop { start, end, .. }) => (*start, *end),
                            _ => {
                                pc += 1;
                                continue;
                            }
                        };
                        let mut finished = false;
                        if let Some(LoopFrame::Loop { remaining, .. }) = loops.last_mut() {
                            *remaining -= 1;
                            finished = *remaining <= 0;
                        }
                        if finished {
                            loops.pop();
                            pc = end as i64 + 1;
                        } else {
                            pc = start as i64 + 1;
                        }
                    }
                    3 => {
                        let (start, end) = match loops.last() {
                            Some(LoopFrame::For { start, end, .. }) => (*start, *end),
                            _ => {
                                pc += 1;
                                continue;
                            }
                        };
                        let mut finished = false;
                        if let Some(LoopFrame::For { var, end_value, step, .. }) = loops.last_mut() {
                            let next = interpreter.vars.get(var).map(|v| v.as_number()).unwrap_or(0.0) + *step;
                            interpreter.vars.set(var, Value::Number(next));
                            let keeps_going = if *step > 0.0 { next <= *end_value + 1e-9 } else { next >= *end_value - 1e-9 };
                            finished = !keeps_going;
                        }
                        if finished {
                            loops.pop();
                            pc = end as i64 + 1;
                        } else {
                            pc = start as i64 + 1;
                        }
                    }
                    _ => pc += 1,
                }
            }

            _ => match host.execute_leaf(action) {
                Ok(LeafResult::Continue) => pc += 1,
                Ok(LeafResult::Stop) => return Outcome::Stopped,
                Ok(LeafResult::SkipRound) => return Outcome::SkippedRound,
                Ok(LeafResult::SetVariables(values)) => {
                    for (name, value) in values {
                        interpreter.vars.set(&name, value);
                    }
                    pc += 1;
                }
                Err(error) => fail!(error),
            },
        }
    }

    Outcome::Completed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::functions;
    use crate::model::Action;

    fn act(kind: ActionKind) -> Action {
        Action::new(kind)
    }

    struct MockHost {
        pub reports: Vec<String>,
        pub leaves: Vec<ActionKind>,
    }

    impl MockHost {
        fn new() -> Self {
            Self { reports: Vec::new(), leaves: Vec::new() }
        }
    }

    impl ScriptHost for MockHost {
        fn get_variable(&self, name: &str) -> Result<Value, String> {
            match name.to_ascii_lowercase().as_str() {
                "count" => Ok(Value::Number(5.0)),
                "mouse_x" => Ok(Value::Number(100.0)),
                "mouse_y" => Ok(Value::Number(200.0)),
                _ => Err(format!("未定义的变量「{}」", name)),
            }
        }

        fn call_function(&self, name: &str, args: &[Value]) -> Result<Value, String> {
            functions::call(name, args).unwrap_or_else(|| Err(format!("未知函数「{}」", name)))
        }

        fn execute_leaf(&mut self, action: &Action) -> Result<LeafResult, String> {
            self.leaves.push(action.kind);
            if action.kind == ActionKind::FindColor {
                return Ok(LeafResult::SetVariables(vec![
                    ("found".into(), Value::Bool(true)),
                    ("found_x".into(), Value::Number(100.0)),
                    ("found_y".into(), Value::Number(200.0)),
                ]));
            }
            Ok(LeafResult::Continue)
        }

        fn report(&mut self, message: &str) {
            self.reports.push(message.to_string());
        }
    }

    fn run_with(actions: Vec<Action>) -> (Outcome, MockHost) {
        let mut host = MockHost::new();
        let outcome = run(&actions, &mut host);
        (outcome, host)
    }

    #[test]
    fn for_sum() {
        let mut init = act(ActionKind::SetVariable);
        init.var_name = "total".into();
        init.expression = "0".into();
        let mut body = act(ActionKind::SetVariable);
        body.var_name = "total".into();
        body.expression = "total + i".into();
        let mut log = act(ActionKind::Log);
        log.expression = "total".into();

        let mut for_action = act(ActionKind::For);
        for_action.var_name = "i".into();
        for_action.param_a = "1".into();
        for_action.param_b = "5".into();
        for_action.param_c = "1".into();

        let actions = vec![init, for_action, body, act(ActionKind::EndBlock), log];
        let (outcome, host) = run_with(actions);
        assert_eq!(outcome, Outcome::Completed);
        assert_eq!(host.reports.last().map(String::as_str), Some("15"));
    }

    #[test]
    fn while_break_continue() {
        let mut init_n = act(ActionKind::SetVariable);
        init_n.var_name = "n".into();
        init_n.expression = "0".into();
        let mut init_total = act(ActionKind::SetVariable);
        init_total.var_name = "total".into();
        init_total.expression = "0".into();

        let mut inc = act(ActionKind::SetVariable);
        inc.var_name = "n".into();
        inc.expression = "n + 1".into();

        let mut if_continue = act(ActionKind::If);
        if_continue.expression = "n == 3".into();
        let mut if_break = act(ActionKind::If);
        if_break.expression = "n == 6".into();
        let mut add = act(ActionKind::SetVariable);
        add.var_name = "total".into();
        add.expression = "total + n".into();

        let mut while_action = act(ActionKind::While);
        while_action.expression = "n < 10".into();
        let mut log = act(ActionKind::Log);
        log.expression = "total".into();

        let actions = vec![
            init_n,
            init_total,
            while_action,
            inc,
            if_continue,
            act(ActionKind::Continue),
            act(ActionKind::EndBlock),
            if_break,
            act(ActionKind::Break),
            act(ActionKind::EndBlock),
            add,
            act(ActionKind::EndBlock),
            log,
        ];
        let (outcome, host) = run_with(actions);
        assert_eq!(outcome, Outcome::Completed);
        assert_eq!(host.reports.last().map(String::as_str), Some("12"));
    }

    #[test]
    fn if_elif_branch() {
        let mut init = act(ActionKind::SetVariable);
        init.var_name = "x".into();
        init.expression = "2".into();
        let mut first = act(ActionKind::If);
        first.expression = "x == 1".into();
        let mut second = act(ActionKind::ElseIf);
        second.expression = "x == 2".into();
        let mut hit = act(ActionKind::Log);
        hit.expression = "\"b\"".into();
        let actions = vec![
            init,
            first,
            act(ActionKind::Log),
            second,
            hit,
            act(ActionKind::EndBlock),
        ];
        let (outcome, host) = run_with(actions);
        assert_eq!(outcome, Outcome::Completed);
        assert_eq!(host.reports.last().map(String::as_str), Some("b"));
    }

    #[test]
    fn find_results_feed_conditions() {
        let mut find = act(ActionKind::FindColor);
        find.operation = "None".into();
        let mut branch = act(ActionKind::If);
        branch.expression = "found".into();
        let mut log = act(ActionKind::Log);
        log.expression = "\"hit \" + found_x".into();
        let actions = vec![find, branch, log, act(ActionKind::EndBlock)];
        let (outcome, host) = run_with(actions);
        assert_eq!(outcome, Outcome::Completed);
        assert_eq!(host.reports.last().map(String::as_str), Some("hit 100"));
    }

    #[test]
    fn undefined_variable_fails() {
        let mut action = act(ActionKind::SetVariable);
        action.var_name = "x".into();
        action.expression = "missing + 1".into();
        let (outcome, host) = run_with(vec![action]);
        assert!(matches!(outcome, Outcome::Failed(_)));
        assert!(host.reports.iter().any(|r| r.contains("未定义")));
    }

    #[test]
    fn loop_zero_skips_body() {
        let mut loop_action = act(ActionKind::Loop);
        loop_action.expression = "0".into();
        let mut log = act(ActionKind::Log);
        log.expression = "\"done\"".into();
        let actions = vec![loop_action, act(ActionKind::Wait), act(ActionKind::EndBlock), log];
        let (outcome, host) = run_with(actions);
        assert_eq!(outcome, Outcome::Completed);
        assert!(host.leaves.is_empty());
        assert_eq!(host.reports.last().map(String::as_str), Some("done"));
    }

    #[test]
    fn structure_errors() {
        let (outcome, _) = run_with(vec![act(ActionKind::While)]);
        assert!(matches!(outcome, Outcome::Failed(_)));
        let (outcome, _) = run_with(vec![act(ActionKind::Break)]);
        assert!(matches!(outcome, Outcome::Failed(_)));
    }
}


