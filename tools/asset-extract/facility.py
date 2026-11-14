"""Prefab transforms and values used by facility gameplay; no client audio is exported."""


def relative_transform(ex, owner, ref, root_go):
    from identities import _transform, _trs, _mul, _qmul
    if not ref or not ref.get("m_PathID"):
        return None
    target = ex.pptr(owner, ref).deref().read()
    if not hasattr(target, "m_LocalPosition"):
        target = _transform(target.m_GameObject.read())

    def pose(transform):
        q = transform.m_LocalRotation
        rotation = [q.x, q.y, q.z, q.w]
        matrix = _trs(transform)
        if transform.m_Father.m_PathID:
            parent_matrix, parent_rotation = pose(transform.m_Father.read())
            matrix = _mul(parent_matrix, matrix)
            rotation = _qmul(parent_rotation, rotation)
        return matrix, rotation

    base, base_rotation = pose(_transform(root_go))
    matrix, rotation = pose(target)
    # Gauss-Jordan inverse supports scaled prefab ancestors as well as rotations.
    augmented = [list(row) + [float(i == j) for j in range(4)] for i, row in enumerate(base)]
    for column in range(4):
        pivot = max(range(column, 4), key=lambda row: abs(augmented[row][column]))
        augmented[column], augmented[pivot] = augmented[pivot], augmented[column]
        divisor = augmented[column][column]
        if abs(divisor) < 1e-12:
            raise ValueError("singular facility transform")
        augmented[column] = [v / divisor for v in augmented[column]]
        for row in range(4):
            if row != column:
                factor = augmented[row][column]
                augmented[row] = [a - factor * b for a, b in zip(augmented[row], augmented[column])]
    relative = _mul([row[4:] for row in augmented], matrix)
    inverse_rotation = [-base_rotation[0], -base_rotation[1], -base_rotation[2], base_rotation[3]]
    return {"local_position": [relative[i][3] for i in range(3)],
            "local_rotation": _qmul(inverse_rotation, rotation)}
