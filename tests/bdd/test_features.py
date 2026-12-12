"""Bind every scenario under tests/features as a pytest test."""

from pytest_bdd import scenarios

scenarios(".")
