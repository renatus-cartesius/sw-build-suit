# Bullet Physics (vendored)

Bullet 3.25 (https://github.com/bulletphysics/bullet3, tag `3.25`), zlib licence (`LICENSE.txt`).
Only `LinearMath`, `BulletCollision` and `BulletDynamics` are included; they are built through
Bullet's own unity files (`bt*All.cpp`) by `../build.rs`. Stormworks links the same library.
