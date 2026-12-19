// Flat C API over Bullet for swb-bullet. Bodies are addressed by index; poses are reported for
// each body's *origin frame* (the vehicle frame it was built in), not its centre of mass.

#include "btBulletDynamicsCommon.h"
#include <vector>
#include <memory>

namespace {

struct Body {
    btRigidBody* rb = nullptr;
    btCollisionShape* shape = nullptr;
    btMotionState* motion = nullptr;
    btVector3 com;  // centre of mass in the origin frame
};

struct Joint {
    btTypedConstraint* c = nullptr;
    bool slider = false;
};

struct World {
    btDefaultCollisionConfiguration config;
    btCollisionDispatcher dispatcher{&config};
    btDbvtBroadphase broadphase;
    btSequentialImpulseConstraintSolver solver;
    btDiscreteDynamicsWorld world{&dispatcher, &broadphase, &solver, &config};
    std::vector<Body> bodies;
    std::vector<Joint> joints;
    std::vector<std::unique_ptr<btCollisionShape>> extra_shapes;
    std::vector<std::unique_ptr<btCollisionShape>> children;
};

btVector3 v3(const float* p) { return btVector3(p[0], p[1], p[2]); }

void put(float* out, const btVector3& v) {
    out[0] = v.x();
    out[1] = v.y();
    out[2] = v.z();
}

// A frame whose X axis is `axis`, placed at `pivot` (both in the body's COM frame).
btTransform axis_frame(const btVector3& pivot, const btVector3& axis) {
    btVector3 x = axis.normalized();
    btVector3 up = fabs(x.y()) < 0.9 ? btVector3(0, 1, 0) : btVector3(1, 0, 0);
    btVector3 z = x.cross(up).normalized();
    btVector3 y = z.cross(x);
    btMatrix3x3 m(x.x(), y.x(), z.x(), x.y(), y.y(), z.y(), x.z(), y.z(), z.z());
    return btTransform(m, pivot);
}

}  // namespace

extern "C" {

void* swbt_world_new(float gx, float gy, float gz) {
    auto* w = new World();
    w->world.setGravity(btVector3(gx, gy, gz));
    return w;
}

void swbt_world_free(void* p) {
    auto* w = static_cast<World*>(p);
    for (auto& j : w->joints) {
        if (j.c) {
            w->world.removeConstraint(j.c);
            delete j.c;
        }
    }
    for (auto& b : w->bodies) {
        w->world.removeRigidBody(b.rb);
        delete b.rb;
        delete b.motion;
        delete b.shape;
    }
    delete w;
}

void swbt_world_set_iterations(void* p, int n) {
    static_cast<World*>(p)->world.getSolverInfo().m_numIterations = n;
}

// Fixed-step update, as games do: stepSimulation(dt, max_substeps, fixed_dt).
int swbt_world_step(void* p, float dt, int max_substeps, float fixed_dt) {
    return static_cast<World*>(p)->world.stepSimulation(dt, max_substeps, fixed_dt);
}

void swbt_add_ground(void* p, float y, float friction) {
    auto* w = static_cast<World*>(p);
    auto* shape = new btStaticPlaneShape(btVector3(0, 1, 0), y);
    w->extra_shapes.emplace_back(shape);
    btRigidBody::btRigidBodyConstructionInfo ci(0, nullptr, shape);
    ci.m_friction = friction;
    auto* rb = new btRigidBody(ci);
    w->world.addRigidBody(rb);
    Body b;
    b.rb = rb;
    b.com = btVector3(0, 0, 0);
    w->bodies.push_back(b);
}

// A dynamic body made of boxes: `boxes` holds n x (cx, cy, cz, hx, hy, hz) in the origin frame.
// inertia_mode 0: Bullet's compound inertia (from the compound's bounding box, as
// btCompoundShape::calculateLocalInertia does); 1: use `inertia` (principal, about the COM).
// Returns the body index.
int swbt_body_new(void* p, const float* boxes, int n, float mass, const float* com, const float* origin, float lin_damp,
                  float ang_damp, float friction, float restitution, int inertia_mode, const float* inertia) {
    auto* w = static_cast<World*>(p);
    auto* compound = new btCompoundShape(true, n);
    btVector3 c = v3(com);
    for (int i = 0; i < n; i++) {
        const float* b = boxes + 6 * i;
        auto* box = new btBoxShape(btVector3(b[3], b[4], b[5]));
        w->children.emplace_back(box);
        btTransform t;
        t.setIdentity();
        t.setOrigin(btVector3(b[0], b[1], b[2]) - c);
        compound->addChildShape(t, box);
    }
    btVector3 local_inertia(0, 0, 0);
    if (mass > 0) {
        if (inertia_mode == 1 && inertia)
            local_inertia = v3(inertia);
        else
            compound->calculateLocalInertia(mass, local_inertia);
    }
    btTransform start;
    start.setIdentity();
    start.setOrigin(v3(origin) + c);
    auto* motion = new btDefaultMotionState(start);
    btRigidBody::btRigidBodyConstructionInfo ci(mass, motion, compound, local_inertia);
    ci.m_linearDamping = lin_damp;
    ci.m_angularDamping = ang_damp;
    ci.m_friction = friction;
    ci.m_restitution = restitution;
    auto* rb = new btRigidBody(ci);
    rb->setActivationState(DISABLE_DEACTIVATION);
    w->world.addRigidBody(rb);
    Body body;
    body.rb = rb;
    body.shape = compound;
    body.motion = motion;
    body.com = c;
    w->bodies.push_back(body);
    return (int)w->bodies.size() - 1;
}

// Pose of the body's origin frame: position, quaternion (x, y, z, w); velocities at the COM.
void swbt_body_get(void* p, int i, float* pos, float* quat, float* linvel, float* angvel) {
    auto& b = static_cast<World*>(p)->bodies[i];
    const btTransform& t = b.rb->getCenterOfMassTransform();
    btQuaternion q = t.getRotation();
    put(pos, t.getOrigin() - t.getBasis() * b.com);
    quat[0] = q.x();
    quat[1] = q.y();
    quat[2] = q.z();
    quat[3] = q.w();
    put(linvel, b.rb->getLinearVelocity());
    put(angvel, b.rb->getAngularVelocity());
}

void swbt_body_com_world(void* p, int i, float* out) {
    put(out, static_cast<World*>(p)->bodies[i].rb->getCenterOfMassPosition());
}

float swbt_body_mass(void* p, int i) {
    float inv = static_cast<World*>(p)->bodies[i].rb->getInvMass();
    return inv > 0 ? 1.0f / inv : 0.0f;
}

void swbt_body_inertia(void* p, int i, float* out) {
    btVector3 inv = static_cast<World*>(p)->bodies[i].rb->getInvInertiaDiagLocal();
    out[0] = inv.x() > 0 ? 1 / inv.x() : 0;
    out[1] = inv.y() > 0 ? 1 / inv.y() : 0;
    out[2] = inv.z() > 0 ? 1 / inv.z() : 0;
}

// Multiplies a body's rotational inertia (principal, about its COM) by `scale`.
void swbt_body_scale_inertia(void* p, int i, float scale) {
    auto* rb = static_cast<World*>(p)->bodies[i].rb;
    btVector3 inv = rb->getInvInertiaDiagLocal();
    btVector3 in(inv.x() > 0 ? scale / inv.x() : 0, inv.y() > 0 ? scale / inv.y() : 0, inv.z() > 0 ? scale / inv.z() : 0);
    rb->setMassProps(1.0f / rb->getInvMass(), in);
    rb->updateInertiaTensor();
}

// Force at a world point (applied over the next step; cleared each step by Bullet).
void swbt_body_force(void* p, int i, const float* f, const float* at) {
    auto& b = static_cast<World*>(p)->bodies[i];
    b.rb->applyForce(v3(f), v3(at) - b.rb->getCenterOfMassPosition());
}

void swbt_body_impulse(void* p, int i, const float* f, const float* at) {
    auto& b = static_cast<World*>(p)->bodies[i];
    b.rb->applyImpulse(v3(f), v3(at) - b.rb->getCenterOfMassPosition());
}

void swbt_body_velocity_at(void* p, int i, const float* at, float* out) {
    auto& b = static_cast<World*>(p)->bodies[i];
    put(out, b.rb->getVelocityInLocalPoint(v3(at) - b.rb->getCenterOfMassPosition()));
}

// Joints. `pivot` and `axis` are in the origin frame shared by both bodies at build time.
int swbt_hinge_new(void* p, int a, int b, const float* pivot, const float* axis) {
    auto* w = static_cast<World*>(p);
    Body& A = w->bodies[a];
    Body& B = w->bodies[b];
    btVector3 pv = v3(pivot), ax = v3(axis);
    auto* h = new btHingeConstraint(*A.rb, *B.rb, pv - A.com, pv - B.com, ax, ax, false);
    w->world.addConstraint(h, true);
    w->joints.push_back({h, false});
    return (int)w->joints.size() - 1;
}

void swbt_hinge_motor(void* p, int j, int enable, float velocity, float max_impulse) {
    auto* h = static_cast<btHingeConstraint*>(static_cast<World*>(p)->joints[j].c);
    h->enableAngularMotor(enable != 0, velocity, max_impulse);
}

void swbt_hinge_limit(void* p, int j, float lo, float hi) {
    static_cast<btHingeConstraint*>(static_cast<World*>(p)->joints[j].c)->setLimit(lo, hi);
}

float swbt_hinge_angle(void* p, int j) {
    return static_cast<btHingeConstraint*>(static_cast<World*>(p)->joints[j].c)->getHingeAngle();
}

int swbt_slider_new(void* p, int a, int b, const float* pivot, const float* axis, float lo, float hi) {
    auto* w = static_cast<World*>(p);
    Body& A = w->bodies[a];
    Body& B = w->bodies[b];
    btVector3 pv = v3(pivot), ax = v3(axis);
    btTransform fa = axis_frame(pv - A.com, ax);
    btTransform fb = axis_frame(pv - B.com, ax);
    auto* s = new btSliderConstraint(*A.rb, *B.rb, fa, fb, true);
    s->setLowerLinLimit(lo);
    s->setUpperLinLimit(hi);
    s->setLowerAngLimit(0);
    s->setUpperAngLimit(0);
    w->world.addConstraint(s, true);
    w->joints.push_back({s, true});
    return (int)w->joints.size() - 1;
}

void swbt_slider_motor(void* p, int j, int enable, float velocity, float max_force) {
    auto* s = static_cast<btSliderConstraint*>(static_cast<World*>(p)->joints[j].c);
    s->setPoweredLinMotor(enable != 0);
    s->setTargetLinMotorVelocity(velocity);
    s->setMaxLinMotorForce(max_force);
}

float swbt_slider_position(void* p, int j) {
    return static_cast<btSliderConstraint*>(static_cast<World*>(p)->joints[j].c)->getLinearPos();
}

int swbt_fixed_new(void* p, int a, int b) {
    auto* w = static_cast<World*>(p);
    Body& A = w->bodies[a];
    Body& B = w->bodies[b];
    btTransform ta = A.rb->getCenterOfMassTransform();
    btTransform tb = B.rb->getCenterOfMassTransform();
    btTransform frameInA = btTransform::getIdentity();
    btTransform frameInB = tb.inverse() * ta;
    auto* f = new btFixedConstraint(*A.rb, *B.rb, frameInA, frameInB);
    w->world.addConstraint(f, true);
    w->joints.push_back({f, false});
    return (int)w->joints.size() - 1;
}

void swbt_joint_remove(void* p, int j) {
    auto* w = static_cast<World*>(p);
    if (j >= 0 && j < (int)w->joints.size() && w->joints[j].c) {
        w->world.removeConstraint(w->joints[j].c);
        delete w->joints[j].c;
        w->joints[j].c = nullptr;
    }
}

}  // extern "C"
