"""Editor inputs leave wheel scrolling to the surrounding view."""
from PySide6.QtWidgets import QComboBox, QDoubleSpinBox, QSpinBox


class ChoiceBox(QComboBox):
    def wheelEvent(self, event) -> None:
        event.ignore()


class NumberBox(QDoubleSpinBox):
    def wheelEvent(self, event) -> None:
        event.ignore()


class IntegerBox(QSpinBox):
    def wheelEvent(self, event) -> None:
        event.ignore()
