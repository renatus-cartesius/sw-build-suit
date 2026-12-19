//! Part behaviours, chosen from the catalog (part id and behaviour class).

use swb_catalog::Part;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ButtonKind {
    Push,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JointDrive {
    /// Free joint (plain pivots, hinges, suspension).
    Free,
    /// Input number = target angle in turns (robotic pivots, hinges).
    Position,
    /// Input number = speed, in units of the part's max speed (velocity pivots, turrets).
    Velocity,
    /// Input number = extension target in metres (pistons).
    Extension,
    /// Spring and damper (suspension).
    Spring,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sensor {
    Altimeter,
    Physics,
    AngularSpeed,
    Tilt,
    LinearSpeed,
    Compass,
    Gps,
    Clock,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Gate {
    Not,
    And,
    Or,
    Xor,
    Nand,
    Nor,
    Add,
    Sub,
    Mul,
    Div,
    Invert,
    Abs,
    Gt,
    Lt,
    Func(String),
    Clamp,
    Threshold,
    Switch,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Behaviour {
    Structure,
    Seat,
    Button(ButtonKind),
    Lever,
    Keypad,
    ConstNum,
    ConstBool,
    Gate(Gate),
    Sensor(Sensor),
    Microcontroller,
    Motor,
    ForceEmitter,
    /// Joint parent (the joint itself is created from the child link).
    Joint(JointDrive),
    Display,
    Battery,
    Transmission,
    MagAll,
}

pub fn behaviour(p: &Part) -> Behaviour {
    use Behaviour::*;
    let id = p.id.as_str();
    match id {
        "microprocessor" => return Microcontroller,
        "altimeter" => return Sensor(self::Sensor::Altimeter),
        "physics_sensor" => return Sensor(self::Sensor::Physics),
        "angular_speed_sensor" => return Sensor(self::Sensor::AngularSpeed),
        "rotation_sensor" => return Sensor(self::Sensor::Tilt),
        "linear_speed_sensor" => return Sensor(self::Sensor::LinearSpeed),
        "compass_sensor" => return Sensor(self::Sensor::Compass),
        "gps_sensor" => return Sensor(self::Sensor::Gps),
        "clock" => return Sensor(self::Sensor::Clock),
        "gate_float_constant" => return ConstNum,
        "gate_bool_constant" => return ConstBool,
        "button_throttle_lever" => return Lever,
        "button_keypad_small" | "button_keypad_large" => return Keypad,
        "button_push" | "button_push_2side" | "button_key" => return Button(ButtonKind::Push),
        "button_toggle" | "button_toggle_2side" | "button_lock" => return Button(ButtonKind::Toggle),
        "magall" => return MagAll,
        _ => {}
    }
    if let Some(g) = gate(id) {
        return Gate(g);
    }
    if id.starts_with("motor_") {
        return Motor;
    }
    if id.starts_with("battery_") {
        return Battery;
    }
    if id.starts_with("trans_") || id.starts_with("torque_gearbox") {
        return Transmission;
    }
    match p.kind {
        1 => Seat,
        2 => ForceEmitter,
        7 if p.child.is_some() => Joint(joint_drive(p)),
        21 | 38 | 43 => Display,
        _ => Structure,
    }
}

fn gate(id: &str) -> Option<Gate> {
    use Gate::*;
    Some(match id {
        "gate_bool_not" => Not,
        "gate_bool_and" => And,
        "gate_bool_or" => Or,
        "gate_bool_xor" => Xor,
        "gate_bool_nand" => Nand,
        "gate_bool_nor" => Nor,
        "gate_float_add" => Add,
        "gate_float_subtract" => Sub,
        "gate_float_multiply" => Mul,
        "gate_float_divide" => Div,
        "gate_float_invert" => Invert,
        "gate_float_abs" => Abs,
        "gate_float_greater_than" => Gt,
        "gate_float_less_than" => Lt,
        "gate_function_small" | "gate_function_large" => Func(String::new()),
        "gate_float_clamp" => Clamp,
        "gate_float_threshold" => Threshold,
        "gate_float_switch" => Switch,
        _ => return None,
    })
}

fn joint_drive(p: &Part) -> JointDrive {
    let labels: Vec<String> = p.nodes.iter().filter(|n| n.input).map(|n| n.label.to_lowercase()).collect();
    let has = |s: &str| labels.iter().any(|l| l.contains(s));
    let prismatic = p.param("constraint_type") == Some(1.0);
    if p.id.contains("suspension") {
        JointDrive::Spring
    } else if prismatic && (has("target") || has("slider") || has("up")) {
        JointDrive::Extension
    } else if has("rotation target") {
        JointDrive::Position
    } else if has("rotational speed") {
        JointDrive::Velocity
    } else {
        JointDrive::Free
    }
}
