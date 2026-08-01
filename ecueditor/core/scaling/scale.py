from __future__ import annotations
import ast
from dataclasses import dataclass
from ecueditor.core.scaling.expression import compile_expression
from ecueditor.core.errors import ScalingError


def _affine_coefficients(source: str) -> tuple[float, float]:
    """Return slope/intercept for a structurally affine expression."""
    try:
        root = ast.parse(
            source.replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&"),
            mode="eval",
        )
    except (SyntaxError, ValueError) as exc:
        raise ScalingError(
            f"no analytic inverse for non-linear expression {source!r}; supply to_byte"
        ) from exc

    def coefficients(node: ast.AST) -> tuple[float, float]:
        if (
            isinstance(node, ast.Constant)
            and isinstance(node.value, (int, float))
            and not isinstance(node.value, bool)
        ):
            return 0.0, float(node.value)
        if isinstance(node, ast.Name) and node.id.casefold() == "x":
            return 1.0, 0.0
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.UAdd, ast.USub)):
            slope, intercept = coefficients(node.operand)
            return (
                (slope, intercept)
                if isinstance(node.op, ast.UAdd)
                else (-slope, -intercept)
            )
        if isinstance(node, ast.BinOp):
            left_slope, left_intercept = coefficients(node.left)
            right_slope, right_intercept = coefficients(node.right)
            if isinstance(node.op, ast.Add):
                return left_slope + right_slope, left_intercept + right_intercept
            if isinstance(node.op, ast.Sub):
                return left_slope - right_slope, left_intercept - right_intercept
            if isinstance(node.op, ast.Mult):
                if left_slope and right_slope:
                    raise ValueError("variable multiplied by variable")
                if left_slope:
                    return left_slope * right_intercept, left_intercept * right_intercept
                return right_slope * left_intercept, right_intercept * left_intercept
            if isinstance(node.op, ast.Div) and not right_slope and right_intercept:
                return left_slope / right_intercept, left_intercept / right_intercept
        raise ValueError("non-affine operation")

    try:
        return coefficients(root.body)
    except (TypeError, ValueError, ZeroDivisionError) as exc:
        raise ScalingError(
            f"no analytic inverse for non-linear expression {source!r}; supply to_byte"
        ) from exc


@dataclass(frozen=True)
class Scale:
    units: str = "raw value"
    expression: str = "x"
    to_byte: str = ""
    format: str = "0.00"
    fine_increment: float = 1.0
    coarse_increment: float = 2.0
    category: str = "Raw Value"

    def to_real(self, raw: int) -> float:
        return compile_expression(self.expression).evaluate(raw)

    def to_raw(self, real: float) -> float:
        if self.to_byte.strip():
            return compile_expression(self.to_byte).evaluate(real)
        f = compile_expression(self.expression)
        if f.is_identity:
            return real
        slope, intercept = _affine_coefficients(self.expression)
        if slope == 0:
            raise ScalingError(f"no analytic inverse for non-linear expression {self.expression!r}; "
                               f"supply to_byte")
        return (real - intercept) / slope

    def decimals(self) -> int:
        return len(self.format.split(".", 1)[1]) if "." in self.format else 0

    def format_value(self, real: float) -> str:
        return f"{real:.{self.decimals()}f}"
